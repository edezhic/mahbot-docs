//! OOXML package reading: the ZIP half of document conversion.
//!
//! [`crate::reading`] owns content-first detection and the PDF arm — the one non-ZIP
//! container; every other format it converts is an OOXML package, read here with the
//! shared `zip` + `quick_xml` plumbing. Word's reader is the module [`docx`], Excel's
//! [`xlsx`]; PowerPoint's slide walk (which also reaches each slide's layout, comments,
//! author registry and diagram data) still lives here, and a slide's tables are modelled by
//! [`pptx_table`]. Charts are read by [`chart`].
//!
//! Invariants: a package that cannot be opened, or whose defining part is absent,
//! degrades to [`DocOutcome::Unreadable`], while a merely missing part costs its own
//! sheet or slide plus a note. Every entry and the parts together are bounded by the shared
//! package layer's two vocabulary bounds ([`crate::package`]), and an artifact is named from the
//! entry's base name alone, so a crafted `../` path cannot escape `out_dir`.
//!
//! A name is resolved by [`crate::names`], and every walk here keeps the part's scopes. The comment
//! and author walks are the exception stated here: they read parts the page view never draws and
//! match their entries by local name alone ([`crate::support::scan_names`]). A part whose bytes are
//! not readable XML is named with the part and the fault the reader found rather than passed off as
//! an unreadable file; one the package cut short answers what it does carry, and the loss is named
//! with the part ([`crate::support::xml_cut_short`] states why a reader answers a cut part that way
//! and a writer refuses it).

use crate::names::Scopes;
use crate::package::PartSource;
use crate::package::content_types::ContentTypes;
use crate::package::family::{
    PPT_BASE, PPTX_CHARTS_PREFIX as PPT_CHARTS_PREFIX,
    PPTX_COMMENT_AUTHORS_PART as PPT_COMMENT_AUTHORS_PART,
    PPTX_DIAGRAMS_PREFIX as PPT_DIAGRAMS_PREFIX, PPTX_EMBEDDINGS_PREFIX as PPT_EMBEDDINGS_PREFIX,
    PPTX_MEDIA_PREFIX as PPT_MEDIA_PREFIX, PPTX_MODERN_AUTHORS_PART as PPT_MODERN_AUTHORS_PART,
    PPTX_SLIDE_LAYOUTS_PREFIX, PPTX_SLIDE_MASTERS_PREFIX, PRESENTATION, REL_AUTHORS,
    REL_COMMENT_AUTHORS, REL_COMMENTS, REL_NOTES_SLIDE, REL_SLIDE_LAYOUT, REL_SLIDE_MASTER,
};
use crate::package::rels::{Declared, Relationship, related_part, targets};
use crate::package::{Entry, Head, Package};
use crate::reading::output::{
    note, slide_comments_header, slide_header, slide_notes_header, text_block, text_lines,
};
use crate::reading::pictures::{self, Crop, Extent, Place, Placement, Transform};
use crate::reading::{DocOutcome, SkipReason, SkippedImages, ensure_out_dir, write_picture};
use crate::support::{
    Step, append_entity, attr, counted, flatten, mark, one_line, part_directory, part_note, rel_id,
    rels_part_for, resolve_part, scan_names, scan_names_in, scan_names_in_checked, step,
};
use crate::unshown::{Unshown, UnshownKind};
use crate::vocabulary::{Family, diagram_marks, ppt_marks};
use quick_xml::Reader;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::rc::Rc;

mod chart;
mod docx;
pub(crate) use docx::{
    AddressPart, AddressSession, AlternateBranches, ContainerAddress, ContainerKind, MoveHalf,
    MoveRangeAddress, NoteKind, PartAddresses, PictureSpan, RevisionKind, StoryIndex, StoryParts,
    property_change_props,
};
pub(crate) use docx::{DOCX_BODY_PART, convert_docx};
pub(crate) mod pptx_table;
mod xlsx;
mod xlsx_drawing;
#[cfg(test)]
pub(crate) use docx::{kept_definition_spans, picture_spans_with_rels};
pub(crate) use xlsx::{SHARED_STRINGS_PART, WORKBOOK_PART, convert_xlsx, is_true};

/// One slide's note, with the slide number the template carries.
fn slide_note(key: &str, number: usize) -> String {
    crate::vocabulary::vocabulary()
        .marks
        .format(key, &[("n", &number.to_string())])
}

/// Extensions of the audio a package embeds.
const EMBEDDED_AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "wav", "m4a", "aac", "ogg", "oga", "wma", "flac", "mid", "midi",
];

/// `path`'s OOXML family, or `None`. The vocabulary's extension lists are the only home of the
/// families' extensions.
#[must_use]
pub(crate) fn family_of(path: &Path) -> Option<Family> {
    [Family::Docx, Family::Xlsx, Family::Pptx]
        .into_iter()
        .find(|family| crate::support::has_extension(path, family.extensions()))
}

/// Extract slide text, comments, speaker notes and embedded images from a
/// `.pptx`/`.pptm` package.
///
/// Comments and replies are read in both encodings a deck carries (legacy ISO 29500
/// `ppt/comments/comment<N>.xml` and the 2018 threaded one), each author resolved
/// through the deck's own registry. The deck's layouts and masters are listed and their
/// text read once before the slides; each slide names the layout it was built on and
/// states the fields it inherits from it.
#[must_use]
pub(crate) fn convert_pptx(bytes: &[u8], out_dir: &Path) -> DocOutcome {
    let Ok(mut archive) = Package::open(bytes) else {
        return unreadable(Family::Pptx);
    };
    let out_dir_existed = out_dir.exists();
    let outcome = convert_pptx_package(&mut archive, out_dir);
    if let Some(error) = archive.fault() {
        discard_artifacts(&outcome, out_dir, out_dir_existed);
        return bound_unreadable(Family::Pptx, error);
    }
    outcome
}

/// [`convert_pptx`] over a package already opened under both bounds.
#[expect(
    clippy::too_many_lines,
    reason = "one deck's whole reading: the layout list, each slide with its notes, comments and \
              diagrams, and the census of the parts no page draws"
)]
fn convert_pptx_package<R: Read + Seek>(archive: &mut Package<R>, out_dir: &Path) -> DocOutcome {
    let presentation = archive
        .read(PRESENTATION)
        .unwrap_or(Entry::Unreadable)
        .bytes();
    let mut notes = Vec::new();
    let (presentation_rels, presentation_rels_xml) =
        relationships_noted_bytes(archive, &rels_part_for(PRESENTATION), &mut notes);
    let presentation_rels = presentation_rels.or_default();
    let Some(parts) = resolve_slide_parts(
        archive,
        presentation.as_deref(),
        &presentation_rels,
        &mut notes,
    ) else {
        return unreadable(Family::Pptx);
    };
    let authors = read_ppt_authors(archive, &presentation_rels, &mut notes);
    let layouts = crate::deck::layouts(&mut Archive::seeded(
        archive,
        presentation.as_deref(),
        presentation_rels_xml.as_deref(),
        &mut notes,
    ));

    ensure_out_dir(out_dir);

    let charts = chart::read_charts(archive, PPT_CHARTS_PREFIX, false);
    let mut unshown = Unshown::default();
    let mut skipped = SkippedImages::default();
    let vector = VectorTexts::load(archive, PPT_MEDIA_PREFIX);
    let mut placements: Vec<Placement> = Vec::new();
    let mut named_objects: HashSet<String> = HashSet::new();
    let content_types = ContentTypes::load(archive);

    let mut blocks = layout_block(&layouts);
    // The deck's layouts by part, so a slide names the entry it was built on without a search.
    let by_part: HashMap<&str, &crate::deck::Listed> = layouts
        .iter()
        .map(|layout| (layout.part.as_str(), layout))
        .collect();
    // A deck's slides share a handful of layouts, so a layout, a master and a repeated diagram are
    // read once for the whole presentation.
    let mut deck = DeckRead {
        diagrams: DiagramCache::default(),
        vector,
        content_types,
        masters: HashMap::new(),
        layouts: HashMap::new(),
        described: HashSet::new(),
    };
    blocks.extend(layout_text_blocks(archive, &layouts, &mut deck, &mut notes));
    for (index, part) in parts.iter().enumerate() {
        let number = index + 1;
        // A slide the presentation declares but the package does not resolve costs its own
        // number and a note: dropping it would renumber the slides after it.
        let Some(part) = part.as_deref() else {
            notes.push(slide_note("note_slide_unreadable", number));
            continue;
        };
        // Everything the slide owns — relationships, and the notes, layout and diagram parts
        // they name — resolves against the directory the package actually put the slide part
        // in, never the conventional `ppt/slides/`.
        let base = part_directory(part);
        let Some(xml) = archive.read(part).unwrap_or(Entry::Unreadable).bytes() else {
            notes.push(slide_note("note_slide_unreadable", number));
            continue;
        };
        // A relationships part that could not be read loses the slide's notes, comments,
        // layout, diagrams and charts at once — the slide's own loss, said once here, and named
        // with the part and the fault instead when the part is the one that could not be read.
        let rels = match relationships_noted(archive, &rels_part_for(part), &mut notes) {
            Rels::List(rels) => Some(rels),
            Rels::Absent => {
                notes.push(slide_note("note_slide_rels_unreadable", number));
                None
            }
            Rels::Named => None,
        };
        let rels = rels.as_deref();
        // The layout is consulted for its title placeholders and for the fields it keeps; its text
        // is read once in the layout block before the slides.
        let layout_part = slide_layout_part(base, rels);
        // The slide's own layout names the deck's entry it was built on, when the deck lists it.
        let layout = layout_part
            .as_deref()
            .and_then(|part| by_part.get(part).copied());
        let layout_read = layout_part.as_deref().and_then(|part| {
            read_layout_cached(
                archive,
                part,
                layout.and_then(|listed| listed.master.as_deref()),
                &mut deck,
                &mut notes,
            )
        });
        let layout_titles = layout_read.as_ref().map(|read| &read.text.titles);
        // A title placeholder names its type on the slide or leaves it to the layout; one that
        // names neither takes the schema's defaults (`obj`, idx 0).
        let is_title = |kind: Option<&str>, idx: Option<&str>| match kind {
            Some("title" | "ctrTitle") => true,
            Some("obj") | None => {
                layout_titles.is_some_and(|titles| titles.contains(idx.unwrap_or("0")))
            }
            Some(_) => false,
        };
        let content_result = {
            let mut media = SlideMedia {
                vector: &mut deck.vector,
                rels,
                base,
                notes: &mut notes,
                slide: number,
                notes_slide: false,
                position: 0,
                pictures: &mut placements,
                named_objects: &mut named_objects,
                content_types: &deck.content_types,
            };
            slide_text(&xml, is_title, false, Some(&mut media))
        };
        let content = match content_result {
            Ok(content) => content,
            Err(reason) => {
                // The slide is present, so a part that will not parse is named with its own name
                // and fault rather than reported as one the package does not hold.
                notes.push(part_malformed_note(part, &reason));
                continue;
            }
        };
        if content.deep {
            notes.push(crate::support::too_deep_note(part));
        }
        crate::support::note_ending(&mut notes, part, content.cut, content.lost_chunk);
        for line in table_lost_notes(number, &content.lost) {
            note_once(&mut notes, line);
        }
        // The charts the slide draws are read where they sit: a chart whose content is printed
        // is not a loss. A slide whose block is not printed marks nothing, so nothing it
        // draws can vanish from both the reading and the report.
        let chart_lines = rels.map_or_else(Vec::new, |rels| {
            // The slide's own walk already named a cut in these bytes, so the scan's line is dropped.
            let (parts, _) = chart::chart_parts(&xml, rels, base, part);
            let (lines, chart_described) = chart::lines(&charts, &parts);
            deck.described.extend(chart_described);
            lines
        });
        let shown_pairs = slide_diagrams(archive, base, &xml, rels, &mut deck.diagrams, &mut notes);
        deck.described.extend(described_parts(&shown_pairs));
        let shown = shown_pairs
            .into_iter()
            .map(|(_, read)| read)
            .collect::<Vec<_>>();
        let hides_master = !shows_master_shapes(&xml, "sld");
        let inherited = if content.title.is_empty()
            && content.lines.is_empty()
            && shown.is_empty()
            && chart_lines.is_empty()
        {
            inherited_field_mark(layout_read.as_deref(), &content.placeholders, hides_master)
        } else {
            None
        };
        blocks.push(slide_block(&SlideBlock {
            number,
            hidden: slide_hidden(&xml),
            layout,
            content: &content,
            diagrams: &shown,
            charts: &chart_lines,
            hides_master,
            inherited: inherited.as_deref(),
        }));
        // The comments block stands between the slide's own block and its notes.
        let comments = slide_comments(archive, base, rels, &authors);
        comments.place(number, &mut blocks, &mut notes);
        slide_notes_block(
            SlideNotesRead {
                archive,
                base,
                rels,
                number,
                vector: &mut deck.vector,
                content_types: &deck.content_types,
                pictures: &mut placements,
                named_objects: &mut named_objects,
                notes: &mut notes,
            },
            &mut blocks,
        );
    }
    unshown.merge(&unopened_parts(
        archive,
        PPT_CHARTS_PREFIX,
        Some(PPT_DIAGRAMS_PREFIX),
        PPT_EMBEDDINGS_PREFIX,
        None, // a PowerPoint package has no chart sheets
        &deck.described,
        &named_objects,
        &mut notes,
    ));
    let (images, statements) = deliver_pictures(
        archive,
        &deck.vector,
        &placements,
        out_dir,
        &mut skipped,
        &mut unshown,
        &mut notes,
    );
    if let Some(block) = crate::reading::pictures::block(&statements) {
        blocks.push(block);
    }
    notes.extend(skipped.notes());
    let description = description(archive, &mut notes);
    let page_text = !blocks.is_empty();
    if let Some(description) = description {
        blocks.insert(0, description);
    }
    let text = blocks.join("\n\n").trim_end().to_string();
    DocOutcome::text(text, images, notes, unshown).with_page_text(page_text)
}

/// What a part's relationship list answered, so a caller can tell a part that declares no list from
/// one whose walk stopped on a fault already named in the report.
enum Rels {
    /// The list the part declares.
    List(Vec<Relationship>),
    /// No list at all: the part is no relationship list, or its entry cannot be read back. The caller
    /// falls back to its conventional parts — the deck and the workbook say the list is the loss, and
    /// the Word callers keep their conventional names silently.
    Absent,
    /// The walk stopped on a fault, or on a cut, whose line the report already carries with the part:
    /// the caller adds no note of its own about the parts the list would have named.
    Named,
}

impl Rels {
    /// The list, or the empty one: a part with no list and one whose fault is already named both
    /// leave the caller with nothing to resolve.
    fn or_default(self) -> Vec<Relationship> {
        match self {
            Self::List(rels) => rels,
            Self::Absent | Self::Named => Vec::new(),
        }
    }
}

/// The document's own description from `docProps/core.xml`, as the `Description:` block that leads
/// a reading, or `None` when the document states none. A part that cannot be read is named among
/// `notes` and the reading goes on without it; a part that is cut short or malformed is named
/// among `notes` and the entries it reached are delivered.
pub(super) fn description<R: Read + Seek>(
    archive: &mut Package<R>,
    notes: &mut Vec<String>,
) -> Option<String> {
    let root_rels =
        relationships_noted(archive, crate::package::family::ROOT_RELS, notes).or_default();
    let part = crate::package::rels::related_part(
        &root_rels,
        "",
        |kind| kind.ends_with("/metadata/core-properties"),
        crate::package::family::CORE_PART,
    );
    let bytes = match archive.read(&part).unwrap_or(Entry::Unreadable) {
        Entry::Bytes(bytes) => bytes,
        Entry::Missing => return None,
        Entry::Unreadable => {
            notes.push(crate::support::part_unreadable_note(&part));
            return None;
        }
    };
    if let Some(line) = crate::support::scan_part(&part, &bytes) {
        note_once(notes, line);
    }
    let entries = crate::package::properties::read(&bytes);
    if entries.is_empty() {
        return None;
    }
    let marks = &crate::vocabulary::vocabulary().marks;
    let body = entries
        .into_iter()
        .map(|(key, value)| {
            marks.format(
                "office_description_entry",
                &[("label", &key), ("value", &value)],
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Some(text_lines(
        mark("block_description"),
        &crate::reading::output::lines_of(&body),
    ))
}

/// The relationships the part at `name` declares, with a fault its walk stopped on named in
/// `notes`: every reader that has a report prints that line rather than reducing it to a generic
/// note. A part cut short delivers the entries it reached, and the loss is named with the part
/// beside them rather than the list being thrown away for one the package never states.
fn relationships_noted<A: PartSource>(
    archive: &mut A,
    name: &str,
    notes: &mut Vec<String>,
) -> Rels {
    relationships_noted_bytes(archive, name, notes).0
}

/// [`relationships_noted`] with the bytes the part was read from, so a later traversal of the same
/// part can use them instead of reading the archive again.
fn relationships_noted_bytes<A: PartSource>(
    archive: &mut A,
    name: &str,
    notes: &mut Vec<String>,
) -> (Rels, Option<Vec<u8>>) {
    let mut lines = Vec::new();
    let entry = archive.read(name);
    let (declared, bytes) = match entry {
        Entry::Bytes(xml) => {
            let declared = if blank(&xml) {
                Ok(Declared {
                    entries: Some(Vec::new()),
                    cut: false,
                    lost_chunk: false,
                })
            } else {
                crate::package::rels::parse(&xml)
            };
            (declared, Some(xml))
        }
        Entry::Missing => (
            Ok(Declared {
                entries: Some(Vec::new()),
                cut: false,
                lost_chunk: false,
            }),
            None,
        ),
        Entry::Unreadable => (
            Ok(Declared {
                entries: None,
                cut: false,
                lost_chunk: false,
            }),
            None,
        ),
    };
    let declared = crate::package::rels::reported(declared, name, &mut lines);
    for line in lines {
        note_once(notes, line);
    }
    let rels = match declared {
        Some(declared) => match declared.entries {
            Some(rels) => Rels::List(rels),
            // A part cut before its own element declares no entry, and the line naming the cut
            // is the loss: the caller adds nothing about the parts it would have named.
            None if declared.cut => Rels::Named,
            None => Rels::Absent,
        },
        None => Rels::Named,
    };
    (rels, bytes)
}

/// The slide parts in presentation order, one slot per slide the presentation declares;
/// a slot is `None` when that slide's relationship cannot be resolved, so the slides
/// after it keep their own number. `None` for the whole list when the package has
/// neither a presentation part nor conventionally named slide parts.
///
/// A presentation part that cannot be read is named with its own name and the fault the reader
/// found, and the conventionally numbered slide parts stand in its place: the order it would have
/// stated is lost, and the loss is said rather than passed off as a deck with numbered slides alone.
/// A part cut short states the order up to the cut, and the conventionally numbered parts stand in
/// only where nothing it names resolves. A missing presentation part keeps the fallback silently.
fn resolve_slide_parts<R: Read + Seek>(
    archive: &mut Package<R>,
    presentation: Option<&[u8]>,
    presentation_rels: &[Relationship],
    notes: &mut Vec<String>,
) -> Option<Vec<Option<String>>> {
    let parts = match presentation {
        Some(xml) => {
            let rels = targets(presentation_rels);
            // A presentation cut short states the slide order up to the cut, and the cut is named.
            let ids = match scan_names_in_checked(xml, PRESENTATION, &["p"], "sldId", rel_id) {
                Ok((ids, lines)) => {
                    notes.extend(lines);
                    ids
                }
                Err(line) => {
                    notes.push(line);
                    Vec::new()
                }
            };
            let parts = ids
                .iter()
                .map(|id| rels.get(id).map(|target| resolve_part(PPT_BASE, target)))
                .collect::<Vec<_>>();
            if parts.iter().any(Option::is_some) {
                // One resolvable slide is enough to trust the declared order.
                parts
            } else {
                // A presentation whose own slide list cannot be resolved: the parts are
                // conventionally numbered, so their names are the order.
                fallback_slide_parts(archive)
            }
        }
        None => fallback_slide_parts(archive),
    };
    if parts.is_empty() && presentation.is_none() {
        None
    } else {
        Some(parts)
    }
}

/// `ppt/slides/slide<N>.xml` in numeric order — the fallback order for a
/// presentation whose relationship list cannot be read.
fn fallback_slide_parts<R: Read + Seek>(archive: &Package<R>) -> Vec<Option<String>> {
    let names = archive.names();
    crate::deck::numbered_slides(&names)
        .into_iter()
        .map(Some)
        .collect()
}

/// A slide's speaker notes, as resolved through the relationships beside the
/// slide part.
enum SlideNotes {
    /// The slide declares no notes part — the usual case.
    None,
    /// The notes part's text lines, and the lines naming a cut or a chunk that is not valid UTF-8
    /// when it held one: the lines around the loss are delivered, and the loss is named with the
    /// part.
    Text {
        part: String,
        lines: Vec<String>,
        losses: Vec<String>,
        /// The notes part's tables that state more columns than this reader reads, by the number
        /// the reading gives each and the columns it left out.
        lost: Vec<(usize, usize)>,
    },
    /// The slide declares a notes part, but the package does not hold it or it could not be read.
    /// A relationships part that could not be read names no notes part here: the caller states
    /// that wider loss once.
    Unreadable,
    /// The notes part is present but not readable XML: its part name and the fault the reader found.
    Malformed(String, String),
}

/// The slide's notes delivery context.
struct SlideNotesRead<'a, R: Read + Seek> {
    archive: &'a mut Package<R>,
    base: &'a str,
    rels: Option<&'a [Relationship]>,
    number: usize,
    vector: &'a mut VectorTexts,
    content_types: &'a ContentTypes,
    pictures: &'a mut Vec<Placement>,
    named_objects: &'a mut HashSet<String>,
    notes: &'a mut Vec<String>,
}

/// The speaker notes a slide declares through `rels` — their targets resolved
/// against the slide part's own directory (`base`) — as their non-empty text
/// lines: never by slide index, and never a note of another slide's. A notes part
/// the slide declares but the package does not hold is [`SlideNotes::Unreadable`];
/// one that is present but not readable XML is [`SlideNotes::Malformed`]; one holding a chunk that
/// is not valid UTF-8 answers the lines around the hole and the line naming it with the part.
fn slide_notes<R: Read + Seek>(read: &mut SlideNotesRead<'_, R>) -> SlideNotes {
    let Some(rels) = read.rels else {
        return SlideNotes::None;
    };
    let Some(target) = rels
        .iter()
        .find(|rel| rel.kind.ends_with(REL_NOTES_SLIDE))
        .map(|rel| rel.target.as_str())
    else {
        return SlideNotes::None;
    };
    let part = resolve_part(read.base, target);
    match read.archive.read(&part).unwrap_or(Entry::Unreadable) {
        Entry::Bytes(xml) => {
            let notes_base = part_directory(&part);
            let notes_rels =
                relationships_noted(read.archive, &rels_part_for(&part), read.notes).or_default();
            let result = {
                let mut media = SlideMedia {
                    vector: read.vector,
                    rels: Some(&notes_rels),
                    base: notes_base,
                    notes: read.notes,
                    slide: read.number,
                    notes_slide: true,
                    position: 0,
                    pictures: read.pictures,
                    named_objects: read.named_objects,
                    content_types: read.content_types,
                };
                slide_text(&xml, |_, _| false, false, Some(&mut media))
            };
            match result {
                Ok(text) => {
                    let mut losses = Vec::new();
                    crate::support::note_ending(&mut losses, &part, text.cut, text.lost_chunk);
                    SlideNotes::Text {
                        part,
                        lines: text.lines,
                        losses,
                        lost: text.lost,
                    }
                }
                Err(reason) => SlideNotes::Malformed(part, reason),
            }
        }
        Entry::Missing | Entry::Unreadable => SlideNotes::Unreadable,
    }
}

/// A slide's comments and their replies, as resolved through the relationships
/// beside the slide part.
#[derive(Default)]
struct SlideComments {
    /// One line per comment or reply, in document order: its author when the deck's
    /// registry resolves the entry's id, then its text flattened to one line.
    lines: Vec<String>,
    /// Whether a comments part the slide declares is missing or is not a comments document.
    lost: bool,
    /// The line naming a comments part whose declaration cannot be unescaped, with the part and the
    /// fault, when one was: the part is named rather than reported as a slide with no comments.
    malformed: Option<String>,
    /// The lines naming the comments parts cut short or holding a chunk that is not valid UTF-8:
    /// the entries around the loss are shown, and the loss is named with each part.
    losses: Vec<String>,
}

impl SlideComments {
    /// Put the slide's comments where they belong: its block of lines after the slide's own
    /// block, and the note naming an unread part among the slide's losses.
    fn place(&self, number: usize, blocks: &mut Vec<String>, notes: &mut Vec<String>) {
        if !self.lines.is_empty() {
            blocks.push(text_lines(&slide_comments_header(number), &self.lines));
        }
        if let Some(line) = &self.malformed {
            notes.push(line.clone());
        } else if self.lost {
            notes.push(slide_note("note_slide_comments_unreadable", number));
        }
        notes.extend(self.losses.iter().cloned());
    }
}

/// The comments and replies a slide declares through `rels` — either encoding, in the
/// order its relationships name them — with each entry's author resolved through the
/// deck's registry. A declared part the package does not hold, or one that is not a comments
/// document, sets [`SlideComments::lost`]; a part that could not be read is named among
/// [`SlideComments::losses`]. A slide declaring both encodings shows both.
fn slide_comments<R: Read + Seek>(
    archive: &mut Package<R>,
    base: &str,
    rels: Option<&[Relationship]>,
    authors: &HashMap<String, String>,
) -> SlideComments {
    let Some(rels) = rels else {
        return SlideComments::default();
    };
    let mut comments = SlideComments::default();
    let mut legacy: Vec<CommentWalk> = Vec::new();
    let mut modern: Vec<CommentWalk> = Vec::new();
    // The legacy kind and the 2018 threaded one both end `/comments`; one walk
    // reads either. Legacy entries print first in relationship order, then the
    // modern entries in file order, with replies included in the numbering.
    for rel in rels.iter().filter(|rel| rel.kind.ends_with(REL_COMMENTS)) {
        let part = resolve_part(base, &rel.target);
        match archive.read(&part).unwrap_or(Entry::Unreadable) {
            Entry::Bytes(xml) => match comment_lines(&xml) {
                Ok(Some(walk)) => {
                    crate::support::note_ending(
                        &mut comments.losses,
                        &part,
                        walk.cut,
                        walk.lost_chunk,
                    );
                    if walk.modern {
                        modern.push(walk);
                    } else {
                        legacy.push(walk);
                    }
                }
                Ok(None) => comments.lost = true,
                Err(fault) => comments.malformed = Some(part_note(&part, &fault)),
            },
            Entry::Missing => comments.lost = true,
            Entry::Unreadable => comments
                .losses
                .push(crate::support::part_unreadable_note(&part)),
        }
    }
    let mut position = 0usize;
    for walk in legacy.iter().chain(modern.iter()) {
        let base = position;
        for entry in &walk.entries {
            let parent_order = entry.parent.map(|parent| base + parent + 1);
            comments.lines.push(entry.line(authors, parent_order));
            position += 1;
        }
    }
    comments
}

/// One comment or reply: the id of the author the deck's registry names it by, its
/// text, whether it answers another entry and which one.
struct CommentEntry {
    author_id: Option<String>,
    text: String,
    /// Whether this entry is a `<reply>`.
    reply: bool,
    /// For a reply, the local index of the entry it answers.
    parent: Option<usize>,
}

impl CommentEntry {
    /// The entry's line: its author followed by `: ` when the registry resolves the id,
    /// then its text as one line ([`flatten`]). Every entry the part holds is shown, so one
    /// with no words prints the no-text mark rather than passing for no comment. A reply also
    /// names the comment it answers. The text is document-controlled and never cut.
    fn line(&self, authors: &HashMap<String, String>, parent_order: Option<usize>) -> String {
        let text = flatten(&self.text);
        let text = if text.is_empty() {
            ppt_marks().no_text.clone()
        } else {
            text
        };
        let author = self.author_id.as_deref().and_then(|id| authors.get(id));
        if self.reply
            && let Some(n) = parent_order
        {
            let n = n.to_string();
            return match author {
                Some(author) => crate::vocabulary::vocabulary().marks.format(
                    "pptx_comment_reply",
                    &[("author", author), ("text", &text), ("n", &n)],
                ),
                None => crate::vocabulary::vocabulary().marks.format(
                    "pptx_comment_reply_no_author",
                    &[("text", &text), ("n", &n)],
                ),
            };
        }
        match author {
            Some(author) => crate::vocabulary::vocabulary()
                .marks
                .format("pptx_comment", &[("author", author), ("text", &text)]),
            None => crate::vocabulary::vocabulary()
                .marks
                .format("pptx_comment_no_author", &[("text", &text)]),
        }
    }
}

/// What a comments part's walk answered: the entries it reached, whether it is a modern
/// threaded part, whether its bytes stopped before the part did, and whether a chunk of it is
/// not valid UTF-8. A cut part delivers what it states, and the caller names each loss with
/// the part.
struct CommentWalk {
    entries: Vec<CommentEntry>,
    modern: bool,
    cut: bool,
    lost_chunk: bool,
}

/// The comments and replies a comments part holds, in document order. One walk serves both
/// encodings: legacy ISO 29500 and the 2018 threaded one.
///
/// `Ok(None)` when the part is no comments document, and `Err` with what stopped the walk — a
/// declaration in it cannot be unescaped, or it nests past the depth bound — so the caller names
/// the part with the fault rather than passing the comments off as a slide with none. A part cut
/// short delivers the entries it reached and says so.
fn comment_lines(xml: &[u8]) -> Result<Option<CommentWalk>, crate::names::Fault> {
    let mut part = Part::new(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut runs = TextRuns::default();
    // The comment walk matches its own entries by local name — it reads a part the page view never
    // draws, in namespaces the vocabulary does not state — but the text runs it shares with the
    // slide walk are resolved through the part's scopes, so only a real `a:t`/`p:text` is text.
    let mut scopes = Scopes::new();
    // The entries open right now, innermost last: a reply is pushed onto the comment it
    // answers, and its text belongs to the innermost entry.
    let mut open: Vec<usize> = Vec::new();
    let mut entries: Vec<CommentEntry> = Vec::new();
    let mut modern = false;
    let mut stopped = false;
    let mut lost_chunk = false;
    loop {
        // A part cut inside a tag is a cut, not a malformed one: what was read before it stands, as
        // it does for a part that ends at an element boundary. Any other fault names the part.
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(crate::names::Fault::Malformed(reason));
            }
        };
        scopes.advance(&event)?;
        if runs.note(&event, &scopes, false) {
            flush_paragraph(&mut runs, open.last().copied(), &mut entries);
        }
        match event {
            Event::Start(event) => {
                if crate::package::comments::pptx_modern_marker(event.local_name().as_ref(), false)
                {
                    modern = true;
                }
                match event.local_name().as_ref() {
                    "cmLst" => part.kind_seen(),
                    "cm" | "reply" => {
                        let reply = event.local_name().as_ref() == "reply";
                        // Text read before the entry opened belongs to no comment: it
                        // is discarded here rather than leaking into this one.
                        runs.discard();
                        let parent = if reply { open.last().copied() } else { None };
                        entries.push(CommentEntry {
                            author_id: attr(&scopes, &event, "authorId")
                                .map(|id| id.trim().to_owned()),
                            text: String::new(),
                            reply,
                            parent,
                        });
                        open.push(entries.len() - 1);
                    }
                    _ => {}
                }
            }
            Event::Empty(event) if event.local_name().as_ref() == "cmLst" => {
                part.kind_seen();
            }
            Event::Empty(event) => {
                if crate::package::comments::pptx_modern_marker(event.local_name().as_ref(), true) {
                    modern = true;
                }
            }
            Event::End(event) => {
                if matches!(event.local_name().as_ref(), "cm" | "reply") {
                    flush_paragraph(&mut runs, open.last().copied(), &mut entries);
                    open.pop();
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    // A part cut short delivers the entries it reached, and its caller names the cut with the part.
    let cut = crate::support::cut_short(stopped, &scopes, lost_chunk);
    if !part.is_the_part() && !cut {
        return Ok(None);
    }
    Ok(Some(CommentWalk {
        entries,
        modern,
        cut,
        lost_chunk,
    }))
}

/// Hand the paragraph `runs` has finished to the innermost open entry, separated from
/// the one before, and clear it: text outside any entry belongs to no comment.
fn flush_paragraph(runs: &mut TextRuns, at: Option<usize>, entries: &mut [CommentEntry]) {
    if let Some(entry) = at.and_then(|index| entries.get_mut(index)) {
        entry.text.push_str(&runs.paragraph);
        entry.text.push(' ');
    }
    runs.discard();
}

/// The names a deck's comments call their authors by, keyed by the ids they carry: the
/// legacy registry and the 2018 one, each falling back to its conventional part.
///
/// A registry the package lacks, or one unreadable, resolves no author; one holding a chunk that is
/// not valid UTF-8 is read around it, and the registry is named with the hole.
fn read_ppt_authors<R: Read + Seek>(
    archive: &mut Package<R>,
    rels: &[Relationship],
    notes: &mut Vec<String>,
) -> HashMap<String, String> {
    let legacy = related_part(
        rels,
        PPT_BASE,
        |kind| kind.ends_with(REL_COMMENT_AUTHORS),
        PPT_COMMENT_AUTHORS_PART,
    );
    let modern = related_part(
        rels,
        PPT_BASE,
        |kind| kind.contains("2018/10") && kind.ends_with(REL_AUTHORS),
        PPT_MODERN_AUTHORS_PART,
    );
    let mut authors = HashMap::new();
    for part in [legacy, modern] {
        let xml = match archive.read(&part).unwrap_or(Entry::Unreadable) {
            Entry::Bytes(xml) => xml,
            Entry::Unreadable => {
                notes.push(crate::support::part_unreadable_note(&part));
                continue;
            }
            Entry::Missing => continue,
        };
        let (names, ending) = scan_names(&xml, &["cmAuthor", "author"], author_entry);
        if ending.report(notes, &part) {
            continue;
        }
        authors.extend(names);
    }
    authors
}

/// One author entry: the id its comments carry and the name they are shown by. One a
/// registry leaves empty names nobody, so the entry is left out and its comments print
/// without an author.
///
/// The name is the file's own text, printed whole as the comment it prefixes is: only what
/// a mark adds around a file's text is bounded here — a field instruction, a link's address
/// — never the text itself.
fn author_entry(event: &BytesStart<'_>) -> Option<(String, String)> {
    // The scan matches the registry's entries by local name alone, so the attributes are the
    // unprefixed ones the format writes; a fresh scope resolves a bare name to exactly those.
    let scopes = Scopes::new();
    let id = attr(&scopes, event, "id")?.trim().to_owned();
    let name = one_line(attr(&scopes, event, "name")?);
    (!name.is_empty()).then_some((id, name))
}

/// A placeholder shape's identity: the `p:ph` `idx` and `type`, either of which a part may leave
/// out.
#[derive(Clone, Default)]
struct PlaceholderKey {
    idx: Option<String>,
    kind: Option<String>,
}

/// One placeholder shape that carries fields, with the types those fields state.
#[derive(Clone, Default)]
struct PlaceholderFields {
    key: PlaceholderKey,
    fields: Vec<String>,
}

/// One open `<p:sp>`: whether it is the title, the placeholder it names, and the fields it carries.
#[derive(Default)]
struct ShapeState {
    title: bool,
    placeholder: Option<PlaceholderKey>,
    fields: Vec<String>,
}

/// A part's `<a:t>` text, split by whether it belongs to the title placeholder.
struct SlideText {
    /// The title placeholder's lines, in part order (empty when there is no title).
    title: Vec<String>,
    /// Every other line the part holds, unchanged from what the reader showed.
    lines: Vec<String>,
    /// The tables that state more columns than this reader reads, by the number the reading gives
    /// each and the columns it left out, so the slide's note names them.
    lost: Vec<(usize, usize)>,
    /// The `idx` values of the title placeholders the part declares.
    titles: HashSet<String>,
    /// The placeholder shapes the part states that carry a field, with the field types.
    placeholders: Vec<PlaceholderFields>,
    /// Whether the part nests past the depth bound: it was read down to it, and the caller names
    /// what it left out.
    deep: bool,
    /// Whether the part stops before its own end: what it states is delivered, and the caller names
    /// the cut with the part.
    cut: bool,
    /// Whether a chunk of the part is not valid UTF-8 and was left out: what it states around the
    /// hole is delivered, and the caller names the hole with the part.
    lost_chunk: bool,
}

/// The text runs one part's walk accumulates: each `<a:t>`'s text joined into the paragraph being
/// read, `<a:br/>` breaking it into lines, and an `<a:fld>`'s type mark followed by its cached
/// result. One implementation, so the slide, diagram and comments walks read a run alike — a
/// legacy comment's `<p:text>` is a run's text too.
#[derive(Default)]
struct TextRuns {
    /// The paragraph being read right now: the run text seen since the last paragraph
    /// end moved it out.
    paragraph: String,
    /// Whether a run's text element is open — `a:t`, or the `p:text` a legacy comment
    /// writes its body in.
    in_text: bool,
    /// How many `<a:fld>` elements are open: a placeholder's prompt text is skipped while its
    /// field's cached result is read.
    fields: usize,
    /// The symbol face the current run names through `a:sym`, with the table family its name
    /// folds to, when it names one.
    symbol: Option<(String, Option<&'static str>)>,
}

/// A field's document-stated label as one mark value: control characters and whitespace folded,
/// `]` removed so a crafted label cannot close the mark, and cut to `max` characters without
/// leaving a trailing space.
pub(crate) fn field_mark_value(value: &str, max: usize) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let mut out = String::new();
    let mut chars = 0;
    for word in cleaned.split_whitespace() {
        let word: String = word.chars().filter(|&character| character != ']').collect();
        if word.is_empty() {
            continue;
        }
        let separator = usize::from(!out.is_empty());
        let room = max.saturating_sub(chars + separator);
        if room == 0 {
            break;
        }
        if separator == 1 {
            out.push(' ');
            chars += 1;
        }
        out.extend(word.chars().take(room));
        chars += word.chars().count().min(room);
    }
    out
}

/// A run's symbol face and its table family.
fn symbol_run(face: Option<String>) -> (String, Option<&'static str>) {
    let face = face.unwrap_or_default();
    let family = crate::symbols::symbols().family(&face);
    (face, family)
}

impl TextRuns {
    /// Note one event of the walk, accumulating run text, and return `true` on the `</a:p>`
    /// that ends a paragraph. A name is read through the part's scopes: a `t` in a namespace the
    /// engine does not know is not a run's text, whatever it is called.
    fn note(&mut self, event: &Event<'_>, scopes: &Scopes, suppress_text: bool) -> bool {
        let visible = !suppress_text || self.fields > 0;
        match event {
            Event::Start(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("a"), "t") | (Some("p"), "text") => self.in_text = true,
                (Some("a"), "br") if visible => self.paragraph.push('\n'),
                (Some("a"), "fld") => {
                    self.field_mark(attr(scopes, event, "type"));
                    self.fields += 1;
                    self.symbol = None;
                }
                (Some("a"), "r") => self.symbol = None,
                (Some("a"), "sym") => {
                    self.symbol = Some(symbol_run(attr(scopes, event, "typeface")));
                }
                _ => {}
            },
            Event::Empty(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("a"), "br") if visible => self.paragraph.push('\n'),
                (Some("a"), "fld") => self.field_mark(attr(scopes, event, "type")),
                (Some("a"), "sym") => {
                    self.symbol = Some(symbol_run(attr(scopes, event, "typeface")));
                }
                _ => {}
            },
            Event::Text(event) if self.in_text && visible => {
                self.push_text(&event.xml10_content());
            }
            Event::GeneralRef(event) if self.in_text && visible => {
                let mut text = String::new();
                append_entity(&mut text, event);
                self.push_text(&text);
            }
            Event::End(event) => {
                let namespace = scopes.namespace(event.name().as_ref());
                let local = event.local_name();
                if namespace == Some("a") && local.as_ref() == "p" {
                    self.symbol = None;
                    return true;
                }
                match (namespace, local.as_ref()) {
                    (Some("a"), "t") | (Some("p"), "text") => self.in_text = false,
                    (Some("a"), "fld") => self.fields = self.fields.saturating_sub(1),
                    _ => {}
                }
            }
            _ => {}
        }
        false
    }

    /// The mark naming what the part states for a field: its type for a drawing field, and the bare
    /// mark when it states none. The field's cached result follows with no separator.
    fn field_mark(&mut self, kind: Option<String>) {
        let max = crate::vocabulary::vocabulary().engine.field_mark_chars_max;
        let kind = kind.unwrap_or_default();
        let kind = field_mark_value(&kind, max);
        let mark = if kind.is_empty() {
            mark("field_empty").to_owned()
        } else {
            crate::vocabulary::vocabulary()
                .marks
                .format("field", &[("instruction", &kind)])
        };
        self.paragraph.push_str(&mark);
    }

    /// Append run text: the slot codes a symbol face states are read through the symbol table,
    /// and ordinary text stands as itself.
    fn push_text(&mut self, text: &str) {
        match &self.symbol {
            Some((face, family)) => {
                let table = crate::symbols::symbols();
                self.paragraph
                    .push_str(&table.reading_run_in(face, *family, text));
            }
            None => self.paragraph.push_str(text),
        }
    }

    /// Clear the paragraph being read: the caller read it where it belongs to no block, so
    /// it must not leak into a later one.
    fn discard(&mut self) {
        self.paragraph.clear();
    }

    /// Move the paragraph being read into `lines` ([`push_lines`]), one line per
    /// `<a:br/>` break.
    fn lines(&mut self, lines: &mut Vec<String>) {
        push_lines(lines, &mut self.paragraph);
    }
}

/// Consume one equation subtree and print what it says into the paragraph being read, so the walk
/// never sees its runs' characters glued together. `None` when the event opens no equation; an
/// equation answers whether a chunk of its bytes is not valid UTF-8, which is the part's own hole for
/// the walk that names it. Every walk that reads a slide's paragraphs — the body and a table's cells
/// — reads its equations here.
///
/// A slide's equation is wrapped in `a14:m` (the 2010 drawing markup's own element).
fn slide_equation(
    reader: &mut Reader<&[u8]>,
    event: &Event<'_>,
    runs: &mut TextRuns,
    scopes: &Scopes,
) -> Option<bool> {
    let Event::Start(start) = event else {
        return None;
    };
    if scopes.namespace(start.name().as_ref()) != Some("a14") || start.local_name().as_ref() != "m"
    {
        return None;
    }
    let engine = &crate::vocabulary::vocabulary().engine;
    let mut lost_chunk = false;
    if let Some(parsed) = crate::math::read(
        reader,
        crate::math::Element::of_start(start),
        engine.math_depth_max,
        engine.math_elements_max,
    ) {
        lost_chunk = parsed.lost_chunk;
        // A display paragraph states each of its equations on a line of its own; an inline one stands
        // where it sits, its mark already separated from the word before it.
        let printed = crate::math::printed(
            &parsed.element,
            parsed.cut,
            engine.math_chars_max,
            &runs.paragraph,
        );
        let display = printed.display;
        for (at, line) in printed.lines.into_iter().enumerate() {
            if display && (at > 0 || !runs.paragraph.is_empty()) {
                runs.paragraph.push('\n');
            }
            runs.paragraph.push_str(&line);
        }
    }
    Some(lost_chunk)
}

/// Consume the subtree whose start tag was just read, through its matching end, answering how many
/// tables it held and whether it held a chunk that is not valid UTF-8: the model walks the part on
/// its own, so a table the walk skips is still one the model counts, and a hole in the subtree is the
/// part's loss for the caller to name. A part that ends inside the subtree answers the tables it read,
/// as every other walk ends where the bytes do.
///
/// The subtree's own scopes are followed as it is consumed, so only an `a:tbl` is counted, and the
/// scope of the element whose start tag opened the subtree closes before the next event.
///
/// # Errors
///
/// The part nests past the depth bound or states a declaration this reader cannot unescape, as
/// [`Scopes::advance`] states them: the caller names the part with the fault.
fn skip_subtree(
    reader: &mut Reader<&[u8]>,
    buffer: &mut Vec<u8>,
    scopes: &mut Scopes,
) -> Result<(usize, bool), crate::names::Fault> {
    let mut depth = 1_usize;
    let mut tables = 0_usize;
    let mut lost_chunk = false;
    loop {
        match step(reader, buffer) {
            Step::Event(event) => {
                scopes.advance(&event)?;
                match event {
                    Event::Start(event) => {
                        depth += 1;
                        if scopes.namespace(event.name().as_ref()) == Some("a")
                            && event.local_name().as_ref() == "tbl"
                        {
                            tables += 1;
                        }
                    }
                    Event::Empty(event) => {
                        if scopes.namespace(event.name().as_ref()) == Some("a")
                            && event.local_name().as_ref() == "tbl"
                        {
                            tables += 1;
                        }
                    }
                    Event::End(_) => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok((tables, lost_chunk));
                        }
                    }
                    Event::Eof => return Ok((tables, lost_chunk)),
                    _ => {}
                }
            }
            Step::Cut | Step::Malformed(_) => return Ok((tables, lost_chunk)),
            Step::LostChunk => lost_chunk = true,
        }
        buffer.clear();
    }
}

/// How much a slide walk has printed: the runs of the paragraph it is in, the lines it has written
/// and its title's lines. A choice that ends with all three unchanged printed nothing.
type Printed = (usize, usize, usize);

/// The `mc:AlternateContent` blocks a walk has open.
///
/// The first choice of a block is the branch a reader that understands it draws, so a later choice
/// is walked over rather than read. The fallback beside a choice is walked over too, unless the
/// caller asks for a fallback beside a choice that printed nothing to be read: a text walk needs
/// that when its first choice was empty, while a non-text walk always takes the first choice.
#[derive(Default)]
pub(crate) struct Alternates {
    /// One entry per open block: whether one of its choices has been taken, which stands however
    /// that choice ends, and whether the choice taken printed nothing, so the fallback beside it is
    /// the branch the page draws.
    blocks: Vec<(bool, bool)>,
    /// One entry per open choice: what the walk had printed when it began.
    started: Vec<Printed>,
    /// Whether a fallback beside a choice that printed nothing is read instead of walked over.
    printed_fallback: bool,
}

impl Alternates {
    /// A walk that reads the first choice and walks over its fallback.
    pub(crate) fn first_choice() -> Self {
        Self::default()
    }

    /// A text walk that reads a fallback beside a choice that printed nothing.
    fn printed() -> Self {
        Self {
            printed_fallback: true,
            ..Self::default()
        }
    }

    /// Note the start of the element `event` names, answering whether its subtree is walked over.
    pub(crate) fn start(&mut self, event: &BytesStart<'_>, scopes: &Scopes) -> bool {
        self.start_with(event, scopes, None)
    }

    /// Note the start of `event` for a text walk that tracks what it has printed.
    fn start_printed(&mut self, event: &BytesStart<'_>, scopes: &Scopes, printed: Printed) -> bool {
        self.start_with(event, scopes, Some(printed))
    }

    fn start_with(
        &mut self,
        event: &BytesStart<'_>,
        scopes: &Scopes,
        printed: Option<Printed>,
    ) -> bool {
        let namespace = scopes.namespace(event.name().as_ref());
        match (namespace, event.local_name().as_ref()) {
            (Some("mc"), "AlternateContent") => {
                self.blocks.push((false, false));
                false
            }
            (Some("mc"), "Choice") if self.blocks.last().is_some_and(|(taken, _)| *taken) => true,
            (Some("mc"), "Choice") => {
                if let Some((taken, _)) = self.blocks.last_mut() {
                    *taken = true;
                }
                if let Some(printed) = printed {
                    self.started.push(printed);
                }
                false
            }
            // A fallback beside a choice that printed something is walked over: the choice is the
            // branch the page draws. A fallback beside a choice that printed nothing, and one
            // standing with no choice before it at all, is that branch itself.
            (Some("mc"), "Fallback") => self
                .blocks
                .last()
                .is_some_and(|(taken, quiet)| *taken && !(self.printed_fallback && *quiet)),
            _ => false,
        }
    }

    /// Note the end of the element `event` names, closing the block it ends.
    pub(crate) fn end(&mut self, event: &BytesEnd<'_>, scopes: &Scopes) {
        self.end_with(event, scopes, None);
    }

    /// Note the end of `event` for a text walk that tracks what it has printed.
    fn end_printed(&mut self, event: &BytesEnd<'_>, scopes: &Scopes, printed: Printed) {
        self.end_with(event, scopes, Some(printed));
    }

    fn end_with(&mut self, event: &BytesEnd<'_>, scopes: &Scopes, printed: Option<Printed>) {
        match (
            scopes.namespace(event.name().as_ref()),
            event.local_name().as_ref(),
        ) {
            (Some("mc"), "Choice") => {
                if self.printed_fallback
                    && let Some(printed) = printed
                    && let Some(started) = self.started.pop()
                    && let Some((_, quiet)) = self.blocks.last_mut()
                {
                    *quiet = printed == started;
                }
            }
            (Some("mc"), "AlternateContent") => {
                self.blocks.pop();
            }
            _ => {}
        }
    }
}

/// The package context a slide walk reads vector drawing text and picture placements through.
struct SlideMedia<'a> {
    vector: &'a mut VectorTexts,
    rels: Option<&'a [Relationship]>,
    base: &'a str,
    notes: &'a mut Vec<String>,
    slide: usize,
    notes_slide: bool,
    position: usize,
    pictures: &'a mut Vec<Placement>,
    named_objects: &'a mut HashSet<String>,
    content_types: &'a ContentTypes,
}

/// The picture a `p:pic` or `xdr:pic` element states: the media part it names, its crop, transform
/// and extent.
#[derive(Default)]
pub(crate) struct PictureCapture {
    pub(crate) part: Option<String>,
    pub(crate) crop: Crop,
    pub(crate) transform: Transform,
    pub(crate) extent: Extent,
}

impl PictureCapture {
    /// The placement this capture states, when it names a media part.
    pub(crate) fn placement(self, place: Place, extent: Extent) -> Option<Placement> {
        let part = self.part?;
        let mut placement = Placement::new(part, place);
        placement.extent = extent;
        placement.crop = self.crop;
        placement.transform = self.transform;
        Some(placement)
    }
}

/// Read one picture-related element of a `p:pic` or `xdr:pic` subtree.
pub(crate) fn capture_picture_element(
    elem: &BytesStart<'_>,
    scopes: &Scopes,
    rels: Option<&[Relationship]>,
    base: &str,
    capture: &mut PictureCapture,
) {
    match (
        scopes.namespace(elem.name().as_ref()),
        elem.local_name().as_ref(),
    ) {
        (Some("a"), "blip") => {
            if let Some(rels) = rels
                && let Some(id) = attr(scopes, elem, "r:embed")
                && let Some(rel) = rels.iter().find(|rel| rel.id == id)
            {
                capture.part = Some(resolve_part(base, &rel.target));
            }
        }
        (Some("a"), "srcRect") => {
            capture.crop = pictures::crop_from_src_rect(
                attr(scopes, elem, "l").as_deref(),
                attr(scopes, elem, "t").as_deref(),
                attr(scopes, elem, "r").as_deref(),
                attr(scopes, elem, "b").as_deref(),
            );
        }
        (Some("a"), "xfrm") => {
            capture.transform.rotation_deg =
                pictures::rotation_from_attr(attr(scopes, elem, "rot").as_deref());
            capture.transform.flip_h =
                pictures::flip_from_attr(attr(scopes, elem, "flipH").as_deref());
            capture.transform.flip_v =
                pictures::flip_from_attr(attr(scopes, elem, "flipV").as_deref());
        }
        (Some("a"), "ext") => {
            if let Some(points) = pictures::extent_points(
                attr(scopes, elem, "cx").as_deref(),
                attr(scopes, elem, "cy").as_deref(),
            ) {
                capture.extent.points = Some(points);
            }
        }
        _ => {}
    }
}

/// Read one picture-related element of a slide's `p:pic` subtree.
fn slide_picture_event(
    event: &BytesStart<'_>,
    scopes: &Scopes,
    media: Option<&SlideMedia<'_>>,
    capture: &mut Option<PictureCapture>,
) {
    let Some(capture) = capture.as_mut() else {
        return;
    };
    let (rels, base) = media.map_or((None, ""), |media| (media.rels, media.base));
    capture_picture_element(event, scopes, rels, base, capture);
}

/// Finish the picture a `p:pic` element stated, recording its placement on the slide.
fn finish_slide_picture(capture: Option<PictureCapture>, media: Option<&mut SlideMedia<'_>>) {
    let Some(mut capture) = capture else {
        return;
    };
    let Some(media) = media else {
        return;
    };
    let position = media.position + 1;
    let place = if media.notes_slide {
        Place::NotesSlide {
            slide: media.slide,
            position,
        }
    } else {
        Place::Slide {
            number: media.slide,
            position,
        }
    };
    let extent = std::mem::take(&mut capture.extent);
    let Some(placement) = capture.placement(place, extent) else {
        return;
    };
    media.position = position;
    media.pictures.push(placement);
}

/// Name an ActiveX control where it sits on a slide.
fn slide_control(
    elem: &BytesStart<'_>,
    scopes: &Scopes,
    media: &mut SlideMedia<'_>,
    lines: &mut Vec<String>,
) {
    lines.push(control_object_line(
        elem,
        scopes,
        media.rels,
        media.base,
        media.content_types,
        media.named_objects,
        None,
    ));
}

/// The program, control flag and relationship identifier an OLE object element states.
#[derive(Default)]
pub(crate) struct OleAttrs {
    pub(crate) prog_id: Option<String>,
    pub(crate) control: bool,
    pub(crate) rel_id: Option<String>,
}

impl OleAttrs {
    pub(crate) fn read_attrs(
        &mut self,
        prog_id: Option<&str>,
        type_attr: Option<&str>,
        rel_id: Option<&str>,
    ) {
        if let Some(value) = prog_id {
            self.prog_id = Some(value.to_owned());
        }
        if type_attr.is_some_and(|kind| kind.eq_ignore_ascii_case("control")) {
            self.control = true;
        }
        if let Some(id) = rel_id {
            self.rel_id = Some(id.to_owned());
        }
    }

    pub(crate) fn read(&mut self, elem: &BytesStart<'_>, scopes: &Scopes) {
        self.read_attrs(
            attr(scopes, elem, "progId")
                .or_else(|| attr(scopes, elem, "ProgID"))
                .as_deref(),
            attr(scopes, elem, "Type").as_deref(),
            attr(scopes, elem, "r:id")
                .or_else(|| attr(scopes, elem, "r:embed"))
                .as_deref(),
        );
    }
}

/// What one embedded-object subtree walk reports to its family.
trait ObjectVisitor {
    type Error;
    fn start(
        &mut self,
        event: &Event,
        start: &BytesStart<'_>,
        scopes: &Scopes,
    ) -> Result<(), Self::Error>;
    fn end(
        &mut self,
        event: &Event,
        end: &BytesEnd<'_>,
        scopes: &Scopes,
    ) -> Result<(), Self::Error>;
    fn fault(&mut self, fault: crate::names::Fault) -> Result<(), Self::Error>;
}

/// Walk one embedded object's subtree through `visitor`, answering whether a chunk was lost.
fn walk_object_subtree<V: ObjectVisitor>(
    reader: &mut Reader<&[u8]>,
    buffer: &mut Vec<u8>,
    scopes: &mut Scopes,
    visitor: &mut V,
) -> Result<bool, V::Error> {
    let mut depth = 1_usize;
    let mut lost_chunk = false;
    loop {
        match step(reader, buffer) {
            Step::Event(event) => {
                if let Err(fault) = scopes.advance(&event) {
                    visitor.fault(fault)?;
                }
                match &event {
                    Event::Start(start) => {
                        depth += 1;
                        visitor.start(&event, start, scopes)?;
                    }
                    Event::Empty(start) => visitor.start(&event, start, scopes)?,
                    Event::End(end) => {
                        visitor.end(&event, end, scopes)?;
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Step::Cut | Step::Malformed(_) => break,
            Step::LostChunk => lost_chunk = true,
        }
        buffer.clear();
    }
    Ok(lost_chunk)
}

struct SlideObjectVisitor<'m, 'a> {
    attrs: OleAttrs,
    tables: usize,
    capture: Option<PictureCapture>,
    media: Option<&'m mut SlideMedia<'a>>,
}

impl ObjectVisitor for SlideObjectVisitor<'_, '_> {
    type Error = crate::names::Fault;

    fn start(
        &mut self,
        event: &Event,
        start: &BytesStart<'_>,
        scopes: &Scopes,
    ) -> Result<(), Self::Error> {
        let namespace = scopes.namespace(start.name().as_ref());
        let local = start.local_name();
        let local = local.as_ref();
        if namespace == Some("a") && local == "tbl" {
            self.tables += 1;
        }
        if matches!(namespace, Some("p" | "a")) && local == "oleObj" {
            self.attrs.read(start, scopes);
        }
        if namespace == Some("p")
            && local == "embed"
            && let Some(id) = attr(scopes, start, "r:id")
        {
            self.attrs.rel_id = Some(id);
        }
        if namespace == Some("p") && local == "pic" && matches!(event, Event::Start(_)) {
            self.capture = Some(PictureCapture::default());
        }
        slide_picture_event(start, scopes, self.media.as_deref(), &mut self.capture);
        Ok(())
    }

    fn end(
        &mut self,
        _event: &Event,
        end: &BytesEnd<'_>,
        scopes: &Scopes,
    ) -> Result<(), Self::Error> {
        let namespace = scopes.namespace(end.name().as_ref());
        let local = end.local_name();
        if namespace == Some("p") && local.as_ref() == "pic" {
            finish_slide_picture(self.capture.take(), self.media.as_deref_mut());
        }
        Ok(())
    }

    fn fault(&mut self, fault: crate::names::Fault) -> Result<(), Self::Error> {
        Err(fault)
    }
}

/// Name one embedded object on a slide where it sits.
fn name_slide_object(
    attrs: &OleAttrs,
    media: Option<&mut SlideMedia<'_>>,
    lines: &mut Vec<String>,
) {
    if let Some(media) = media {
        lines.push(named_object_at(
            attrs,
            false,
            media.rels,
            media.base,
            media.content_types,
            media.named_objects,
            None,
        ));
    }
}

/// Walk an embedded object's subtree on a slide: name its kind where it sits, mark its embedded
/// part as named, and record the preview picture it carries as an ordinary picture.
fn slide_object(
    attrs: OleAttrs,
    reader: &mut Reader<&[u8]>,
    buffer: &mut Vec<u8>,
    scopes: &mut Scopes,
    media: Option<&mut SlideMedia<'_>>,
    lines: &mut Vec<String>,
) -> Result<(usize, bool), crate::names::Fault> {
    let mut visitor = SlideObjectVisitor {
        attrs,
        tables: 0,
        capture: None,
        media,
    };
    let lost_chunk = walk_object_subtree(reader, buffer, scopes, &mut visitor)?;
    let SlideObjectVisitor {
        attrs,
        tables,
        capture,
        mut media,
    } = visitor;
    finish_slide_picture(capture, media.as_deref_mut());
    name_slide_object(&attrs, media, lines);
    Ok((tables, lost_chunk))
}

/// One vector drawing reference's surroundings, shared by the slide and workbook walks.
struct VectorSite<'a> {
    rels: &'a [Relationship],
    base: &'a str,
    vector: &'a mut VectorTexts,
    notes: &'a mut Vec<String>,
    lines: &'a mut Vec<String>,
    seen: Option<&'a mut HashSet<String>>,
}

/// Print the text a vector drawing reference carries where the drawing sits.
fn vector_text_at(elem: &BytesStart<'_>, scopes: &Scopes, site: &mut VectorSite<'_>) {
    let Some(part) = attr(scopes, elem, "r:embed").and_then(|id| {
        site.rels
            .iter()
            .find(|rel| rel.id == id)
            .map(|rel| resolve_part(site.base, &rel.target))
    }) else {
        return;
    };
    if let Some(seen) = site.seen.as_mut()
        && !seen.insert(part.clone())
    {
        return;
    }
    site.vector.push(&part, site.notes, site.lines);
}

/// Print the text a vector drawing reference in a slide carries where the drawing sits.
fn slide_vector_text(
    elem: &BytesStart<'_>,
    scopes: &Scopes,
    media: Option<&mut SlideMedia<'_>>,
    lines: &mut Vec<String>,
    anchors: &mut [HashSet<String>],
) {
    if anchors.is_empty() {
        return;
    }
    let Some(media) = media else {
        return;
    };
    let SlideMedia {
        vector,
        rels,
        base,
        notes,
        ..
    } = media;
    let Some(rels) = rels else {
        return;
    };
    let mut site = VectorSite {
        rels,
        base,
        vector,
        notes,
        lines,
        seen: anchors.last_mut(),
    };
    vector_text_at(elem, scopes, &mut site);
}

/// Whether `xml`'s root element is `element` in the presentation namespace. A part whose first
/// event is cut or malformed answers true, so the walk names its fault rather than a missing root.
fn has_root(xml: &[u8], element: &str) -> bool {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                if scopes.advance(&event).is_err() {
                    return true;
                }
                match event {
                    Event::Start(start) | Event::Empty(start) => {
                        return scopes.namespace(start.name().as_ref()) == Some("p")
                            && start.local_name().as_ref() == element;
                    }
                    Event::Eof => return false,
                    _ => {}
                }
            }
            Step::LostChunk => {}
            Step::Cut | Step::Malformed(_) => return true,
        }
    }
}

/// A part's `<a:t>` text, in document order: a newline at `<a:br/>` and each `<a:p>` end, a field's
/// mark and cached result in place. Text of a `<p:sp>` whose `<p:ph>` declares the title goes to
/// [`SlideText::title`]; everything else to [`SlideText::lines`], except a table's cell text, which
/// prints as a table block where the table sits. A layout or master walk skips placeholder prompt
/// text while reading its fields. `is_title` receives each `<p:ph>`'s `type` and `idx`. Empty
/// paragraphs are dropped; `Err` with the fault on any XML error that is no cut, a declaration this
/// reader cannot unescape among them. A part cut short, and one holding a chunk that is not valid
/// UTF-8, answer the text they reached and say what they lost, for the caller to name with the part.
#[expect(
    clippy::too_many_lines,
    reason = "one walk of a slide part, with a line for each bound it can reach and the reason it \
              names the part with"
)]
fn slide_text(
    xml: &[u8],
    is_title: impl Fn(Option<&str>, Option<&str>) -> bool,
    prompt_placeholders: bool,
    mut media: Option<&mut SlideMedia<'_>>,
) -> Result<SlideText, String> {
    // A slide holding no table needs no table walk: the model parses the part a second time, so it
    // is asked for only where a table is stated. The probe reads the element's own name, not the
    // prefix a part spells it with, so a default-namespaced `<tbl>` is found as one.
    let tables = if xml.windows(b"tbl".len()).any(|window| window == b"tbl") {
        pptx_table::tables(xml)
    } else {
        Vec::new()
    };
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    // One entry per open `<p:sp>`: whether that shape is the title, the placeholder it names and
    // the fields it carries. `<p:ph>` sets the innermost entry, and a run with no shape open is
    // body text.
    let mut shapes: Vec<ShapeState> = Vec::new();
    let mut runs = TextRuns::default();
    let mut title = Vec::new();
    let mut lines = Vec::new();
    let mut titles: HashSet<String> = HashSet::new();
    let mut placeholders: Vec<PlaceholderFields> = Vec::new();
    // How many `a:tbl` elements are open, so their cells' paragraphs never flush into the body,
    // and which table of the part is being printed, so each block is numbered in document order.
    let mut tables_open = 0_usize;
    let mut table_number = 0_usize;
    let mut table_index = 0_usize;
    let mut lost: Vec<(usize, usize)> = Vec::new();
    let mut anchors: Vec<HashSet<String>> = Vec::new();
    let mut picture_capture: Option<PictureCapture> = None;
    let mut alternates = Alternates::printed();
    let mut scopes = Scopes::new();
    let mut cut = false;
    let mut lost_chunk = false;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            // A part cut short states the text it reached, and the caller names the cut with the
            // part; a fault that is no cut names the part and the fault instead.
            Step::Cut => {
                cut = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(reason);
            }
        };
        // The scopes advance before the name is resolved: an element's own declarations apply to its
        // own name as well as to everything below it. A part whose scope cannot be resolved stops
        // the walk here, and is named with its part and fault. A part nested past the bound is read
        // down to it and named by the caller; a declaration that cannot be unescaped leaves no name
        // below it resolvable, so the walk stops there.
        if let Err(fault) = scopes.advance(&event)
            && let Some(reason) = crate::support::scope_fault(&fault)
        {
            return Err(reason);
        }
        let printed = (runs.paragraph.len(), lines.len(), title.len());
        match &event {
            // A later choice, and a fallback beside a choice that printed something, are walked
            // over: their tables are still tables of the part, so the walk keeps counting them.
            Event::Start(start) if alternates.start_printed(start, &scopes, printed) => {
                match skip_subtree(&mut reader, &mut buffer, &mut scopes) {
                    Ok((tables, holed)) => {
                        table_index += tables;
                        lost_chunk |= holed;
                    }
                    Err(fault) => match crate::support::scope_fault(&fault) {
                        Some(reason) => return Err(reason),
                        None => break,
                    },
                }
                continue;
            }
            Event::End(end) => alternates.end_printed(end, &scopes, printed),
            _ => {}
        }
        // An embedded object is named where it sits: its preview is not document text, while the
        // tables it states still count against the part's table list.
        if let Event::Start(start) | Event::Empty(start) = &event
            && matches!(
                (
                    scopes.namespace(start.name().as_ref()),
                    start.local_name().as_ref()
                ),
                (Some("p" | "a"), "oleObj")
            )
        {
            let mut attrs = OleAttrs::default();
            attrs.read(start, &scopes);
            if matches!(&event, Event::Empty(_)) {
                name_slide_object(&attrs, media.as_deref_mut(), &mut lines);
                continue;
            }
            match slide_object(
                attrs,
                &mut reader,
                &mut buffer,
                &mut scopes,
                media.as_deref_mut(),
                &mut lines,
            ) {
                Ok((tables, holed)) => {
                    table_index += tables;
                    lost_chunk |= holed;
                }
                Err(fault) => match crate::support::scope_fault(&fault) {
                    Some(reason) => return Err(reason),
                    None => break,
                },
            }
            continue;
        }
        // An equation is content of its own, printed as what it says rather than as its runs'
        // characters glued together; its subtree is consumed whole, so the walk never sees it.
        if let Some(holed) = slide_equation(&mut reader, &event, &mut runs, &scopes) {
            lost_chunk |= holed;
            // The equation's own subtree is consumed through its matching end, so the wrapper's
            // scope closes before the next event.
            scopes.consumed();
            continue;
        }
        // Note the runs first, so a paragraph accumulates whichever event is
        // the one that ends it. A placeholder's prompt text is not text: in a layout or master
        // walk its runs are skipped, while a field's cached result inside one is still read.
        let suppress = prompt_placeholders
            && shapes
                .last()
                .is_some_and(|shape| shape.placeholder.is_some());
        let ended = runs.note(&event, &scopes, suppress);
        match event {
            Event::Start(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("p"), "sp") => shapes.push(ShapeState::default()),
                (Some("p"), "ph") => {
                    note_placeholder(&mut shapes, &event, &scopes, &is_title, &mut titles);
                }
                (Some("a"), "fld") => {
                    if let Some(shape) = shapes.last_mut() {
                        shape.fields.push(
                            attr(&scopes, &event, "type")
                                .unwrap_or_default()
                                .trim()
                                .to_owned(),
                        );
                    }
                }
                (Some("a"), "tbl") => {
                    tables_open += 1;
                    table_number += 1;
                    slide_table(&tables, table_index, table_number, &mut lines, &mut lost);
                    table_index += 1;
                }
                (Some("p"), "control") => {
                    if let Some(media) = media.as_deref_mut() {
                        slide_control(&event, &scopes, media, &mut lines);
                    }
                }
                (Some("p"), "pic") => {
                    anchors.push(HashSet::new());
                    picture_capture = Some(PictureCapture::default());
                }
                (Some("a"), "srcRect" | "xfrm" | "ext") => {
                    slide_picture_event(&event, &scopes, media.as_deref(), &mut picture_capture);
                }
                (Some("a"), "blip") | (Some("asvg"), "svgBlip") => {
                    slide_picture_event(&event, &scopes, media.as_deref(), &mut picture_capture);
                    slide_vector_text(
                        &event,
                        &scopes,
                        media.as_deref_mut(),
                        &mut lines,
                        &mut anchors,
                    );
                }
                _ => {}
            },
            Event::Empty(event) => {
                match (
                    scopes.namespace(event.name().as_ref()),
                    event.local_name().as_ref(),
                ) {
                    (Some("p"), "ph") => {
                        note_placeholder(&mut shapes, &event, &scopes, &is_title, &mut titles);
                    }
                    (Some("a"), "fld") => {
                        if let Some(shape) = shapes.last_mut() {
                            shape.fields.push(
                                attr(&scopes, &event, "type")
                                    .unwrap_or_default()
                                    .trim()
                                    .to_owned(),
                            );
                        }
                    }
                    (Some("a"), "tbl") => {
                        table_number += 1;
                        slide_table(&tables, table_index, table_number, &mut lines, &mut lost);
                        table_index += 1;
                    }
                    (Some("p"), "control") => {
                        if let Some(media) = media.as_deref_mut() {
                            slide_control(&event, &scopes, media, &mut lines);
                        }
                    }
                    (Some("a"), "srcRect" | "xfrm" | "ext") => {
                        slide_picture_event(
                            &event,
                            &scopes,
                            media.as_deref(),
                            &mut picture_capture,
                        );
                    }
                    (Some("a"), "blip") | (Some("asvg"), "svgBlip") => {
                        slide_picture_event(
                            &event,
                            &scopes,
                            media.as_deref(),
                            &mut picture_capture,
                        );
                        slide_vector_text(
                            &event,
                            &scopes,
                            media.as_deref_mut(),
                            &mut lines,
                            &mut anchors,
                        );
                    }
                    _ => {}
                }
            }
            Event::End(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("p"), "pic") => {
                    anchors.pop();
                    finish_slide_picture(picture_capture.take(), media.as_deref_mut());
                }
                (Some("p"), "sp") => {
                    if let Some(shape) = shapes.pop()
                        && let Some(key) = shape.placeholder
                    {
                        placeholders.push(PlaceholderFields {
                            key,
                            fields: shape.fields,
                        });
                    }
                }
                (Some("a"), "tbl") => tables_open = tables_open.saturating_sub(1),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        if ended {
            // The shape a paragraph sits in is still open here, so its title flag is paragraph's
            // own. A table's cell text is printed by its block, not as a body line.
            if tables_open > 0 {
                runs.discard();
            } else if shapes.last().is_some_and(|shape| shape.title) {
                runs.lines(&mut title);
            } else {
                runs.lines(&mut lines);
            }
        }
    }
    Ok(SlideText {
        title,
        lines,
        lost,
        titles,
        placeholders,
        deep: scopes.too_deep(),
        cut: crate::support::cut_short(cut, &scopes, lost_chunk),
        lost_chunk,
    })
}

/// A slide's speaker notes: the block they print as, or the note that says they could not be read.
/// The slide declares a notes part, so the text it holds is lost — said, rather than reported as a
/// slide with no notes.
fn slide_notes_block<R: Read + Seek>(mut read: SlideNotesRead<'_, R>, blocks: &mut Vec<String>) {
    let number = read.number;
    match slide_notes(&mut read) {
        SlideNotes::Text {
            part,
            lines,
            losses,
            lost,
        } => {
            if !lines.is_empty() {
                blocks.push(text_lines(&slide_notes_header(number), &lines));
            }
            read.notes.extend(losses);
            for line in part_table_lost_notes(&part, &lost) {
                note_once(read.notes, line);
            }
        }
        SlideNotes::Unreadable => read
            .notes
            .push(slide_note("note_slide_notes_unreadable", number)),
        SlideNotes::Malformed(part, reason) => {
            read.notes.push(part_malformed_note(&part, &reason));
        }
        SlideNotes::None => {}
    }
}

/// The notes a slide's tables raise: a table that states more columns than this reader reads keeps
/// the columns it read and names the ones it left out, so a reading never drops text silently.
fn table_lost_notes(number: usize, lost: &[(usize, usize)]) -> Vec<String> {
    let n = number.to_string();
    lost_column_notes("note_slide_table_columns_left_out", ("n", &n), lost)
}

/// Print the table at `index`, numbered `number`, and name the columns it states past the reader's
/// bound.
fn slide_table(
    tables: &[pptx_table::Table],
    index: usize,
    number: usize,
    lines: &mut Vec<String>,
    lost: &mut Vec<(usize, usize)>,
) {
    if let Some(table) = tables.get(index) {
        lines.extend(table_lines(number, table));
        if table.stated_columns > table.columns {
            lost.push((number, table.stated_columns - table.columns));
        }
    }
}

/// The lines one table prints: its summary, then one line per grid row, each cell labelled and its
/// paragraphs joined on the cell's one line. Every row states every column, so an absorbed cell keeps
/// its place as an empty one; the merge's origin states the columns it spans and every absorbed cell
/// states the cell it is part of. The Word arm prints its rows the same way.
fn table_lines(number: usize, table: &pptx_table::Table) -> Vec<String> {
    let rows = counted(table.rows, mark("table_row_noun"));
    let columns = counted(table.columns, mark("table_column_noun"));
    let mut lines = vec![note(
        "block_table_summary",
        &[
            ("n", &number.to_string()),
            ("rows", &rows),
            ("columns", &columns),
        ],
    )];
    for row in 0..table.rows {
        let cells = (0..table.columns)
            .map(|column| cell_text(table, row, column))
            .collect::<Vec<_>>()
            .join(" | ");
        let mut line = note(
            "block_table_row",
            &[("n", &(row + 1).to_string()), ("cells", &cells)],
        );
        if cells.is_empty() {
            let trimmed = line.trim_end().len();
            line.truncate(trimmed);
        }
        lines.push(line);
    }
    lines
}

/// One cell's token: its label, the merge annotations its place states, and its text. A slot the
/// part states no cell for, and an absorbed cell, print an empty value.
fn cell_text(table: &pptx_table::Table, row: usize, column: usize) -> String {
    let Some(cell) = table.cell(row, column) else {
        return cell_token(column + 1, "", &[]);
    };
    if cell.owner != (row, column) {
        let part_of = cell_annotation(
            "table_cell_part_of",
            &[
                ("r", &(cell.owner.0 + 1).to_string()),
                ("c", &(cell.owner.1 + 1).to_string()),
            ],
        );
        return cell_token(column + 1, "", &[part_of]);
    }
    let text = cell
        .lines
        .iter()
        .map(|line| flatten(line))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut notes = Vec::new();
    if cell.columns > 1 {
        notes.push(cell_annotation(
            "table_cell_spans",
            &[
                ("a", &(column + 1).to_string()),
                ("b", &(column + cell.columns).to_string()),
            ],
        ));
    }
    cell_token(column + 1, &text, &notes)
}

/// One cell annotation without its outer parentheses, the shape the cell token's `(marks)` slot
/// takes.
fn cell_annotation(key: &str, values: &[(&str, &str)]) -> String {
    let text = note(key, values);
    text.strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(&text)
        .to_owned()
}

/// One cell token in the Word table shape: `C{n}: value` or `C{n} (marks): value`, with the space
/// after an empty value trimmed.
fn cell_token(column: usize, value: &str, notes: &[String]) -> String {
    let n = column.to_string();
    let mut token = if notes.is_empty() {
        note("block_table_cell", &[("n", &n), ("value", value)])
    } else {
        note(
            "block_table_cell_marks",
            &[("n", &n), ("marks", &notes.join(", ")), ("value", value)],
        )
    };
    if value.is_empty() {
        let trimmed = token.trim_end().len();
        token.truncate(trimmed);
    }
    token
}

/// Set the innermost open `<p:sp>`'s title flag from a `<p:ph>`; a no-op when no shape is open.
fn note_placeholder(
    shapes: &mut [ShapeState],
    event: &BytesStart<'_>,
    scopes: &Scopes,
    is_title: &impl Fn(Option<&str>, Option<&str>) -> bool,
    titles: &mut HashSet<String>,
) {
    let kind = attr(scopes, event, "type");
    let idx = attr(scopes, event, "idx");
    if let Some(shape) = shapes.last_mut() {
        shape.title = is_title(kind.as_deref(), idx.as_deref());
        shape.placeholder = Some(PlaceholderKey {
            idx: idx.clone(),
            kind: kind.clone(),
        });
    }
    if matches!(kind.as_deref(), Some("title" | "ctrTitle")) {
        titles.insert(idx.unwrap_or_else(|| "0".to_owned()));
    }
}

/// Move `current` into `lines`, one trimmed line per `<a:br/>` break, dropping empties.
fn push_lines(lines: &mut Vec<String>, current: &mut String) {
    for line in std::mem::take(current).split('\n') {
        let line = line.trim();
        if !line.is_empty() {
            lines.push(line.to_owned());
        }
    }
}

/// Whether the presentation hides the slide (`<p:sld ... show="0">`). The attribute is the
/// element's own unprefixed `show`, so `showMasterSp`/`showMasterPhAnim` are not mistaken for it,
/// and the element is the presentation namespace's `sld`, not any `sld`.
///
/// A hole in the slide's bytes is the slide's own walk's to name, which reads them too: this scan has
/// no part to name ([`scan_names_in`]).
fn slide_hidden(xml: &[u8]) -> bool {
    scan_names_in(xml, &["p"], "sld", |scopes, event| {
        attr(scopes, event, "show")
    })
    .and_then(|(values, _)| values.into_iter().next())
    .is_some_and(|value| value == "0" || value.eq_ignore_ascii_case("false"))
}

/// The reading's view of a package for [`crate::deck::layouts`]: a part's bytes read from the archive
/// when the traversal asks for it, and dropped once it has been read. The traversal reads each part
/// it names once, so the reading holds one part at a time however many parts a deck states.
struct Archive<'a, R: Read + Seek> {
    zip: &'a mut Package<R>,
    presentation: Option<&'a [u8]>,
    /// The presentation relationship bytes the caller already read, so the traversal does not read
    /// that part again.
    presentation_rels: Option<&'a [u8]>,
    /// The notes the traversal raises about a part it could not read: a malformed layout, master or
    /// relationship list is named with its own name and the fault, as the page view names it.
    unreadable: &'a mut Vec<String>,
}

impl<'a, R: Read + Seek> Archive<'a, R> {
    /// The reading's view of `archive`, seeded with the presentation part's bytes the caller already
    /// read, so the deck's one traversal does not read it a second time.
    fn seeded(
        archive: &'a mut Package<R>,
        presentation: Option<&'a [u8]>,
        presentation_rels: Option<&'a [u8]>,
        notes: &'a mut Vec<String>,
    ) -> Self {
        Self {
            zip: archive,
            presentation,
            presentation_rels,
            unreadable: notes,
        }
    }
}

impl<R: Read + Seek> crate::deck::Parts for Archive<'_, R> {
    fn part(&mut self, name: &str) -> Option<Cow<'_, [u8]>> {
        if name == PRESENTATION {
            return self.presentation.map(Cow::Borrowed);
        }
        if name == rels_part_for(PRESENTATION)
            && let Some(bytes) = self.presentation_rels
        {
            return Some(Cow::Borrowed(bytes));
        }
        self.zip
            .read(name)
            .unwrap_or(Entry::Unreadable)
            .bytes()
            .map(Cow::Owned)
    }

    fn holds(&mut self, name: &str) -> bool {
        if name == PRESENTATION && self.presentation.is_some() {
            return true;
        }
        self.zip.holds(name)
    }

    fn names(&mut self) -> Vec<String> {
        self.zip.names()
    }

    /// A part the traversal could not read whole is named once: the presentation's own list is read
    /// here and by the reading, so a cut part would otherwise be named twice.
    fn unreadable(&mut self, line: String) {
        note_once(self.unreadable, line);
    }
}

/// The deck's layout list as a block, or no block for a deck that carries no layout: its entries
/// stand before its first slide, in master order then layout order.
fn layout_block(layouts: &[crate::deck::Listed]) -> Vec<String> {
    if layouts.is_empty() {
        return Vec::new();
    }
    let entries = layouts
        .iter()
        .map(crate::deck::Listed::entry)
        .collect::<Vec<_>>();
    vec![text_lines(&note("pptx_layouts_header", &[]), &entries)]
}

/// The part a slide's layout relationship names, resolved against the slide's own directory.
fn slide_layout_part(base: &str, rels: Option<&[Relationship]>) -> Option<String> {
    let target = rels?
        .iter()
        .find(|rel| rel.kind.ends_with(REL_SLIDE_LAYOUT))
        .map(|rel| rel.target.as_str())?;
    Some(resolve_part(base, target))
}

/// What reading one layout or master part answered: its block lines before diagram sections, the
/// title placeholder indices, the placeholder shapes carrying fields, whether it hides the master's
/// shapes, and its diagrams.
#[derive(Default)]
struct PartText {
    present: bool,
    lines: Vec<String>,
    titles: HashSet<String>,
    placeholders: Vec<PlaceholderFields>,
    hides_master: bool,
    diagrams: Vec<(Option<String>, DiagramRead)>,
}

/// A layout read once: its own text and the placeholder fields of the master behind it.
struct LayoutRead {
    text: PartText,
    master_placeholders: Vec<PlaceholderFields>,
}

/// The caches and delivered-diagram set one deck reading threads through its layout, master and
/// slide walks.
struct DeckRead {
    diagrams: DiagramCache,
    vector: VectorTexts,
    content_types: ContentTypes,
    masters: HashMap<String, Option<Rc<PartText>>>,
    layouts: HashMap<String, Option<Rc<LayoutRead>>>,
    described: HashSet<String>,
}

/// Whether a part's root element shows the shapes behind it: `showMasterSp` absent or true shows
/// them, and `0`/`false` hides them.
fn shows_master_shapes(xml: &[u8], element: &str) -> bool {
    scan_names_in(xml, &["p"], element, |scopes, event| {
        attr(scopes, event, "showMasterSp")
    })
    .and_then(|(values, _)| values.into_iter().next())
    .is_none_or(|value| !(value == "0" || value.eq_ignore_ascii_case("false")))
}

/// Push one note unless the same line is already reported.
fn note_once(notes: &mut Vec<String>, line: String) {
    if !notes.contains(&line) {
        notes.push(line);
    }
}

/// The lost-columns notes one table list raises under `template`, with `subject` naming the
/// slide or part the tables belong to.
fn lost_column_notes(
    template: &str,
    subject: (&str, &str),
    lost: &[(usize, usize)],
) -> Vec<String> {
    lost.iter()
        .map(|(table, left_out)| {
            let table = table.to_string();
            let count = counted(*left_out, mark("table_column_noun"));
            note(template, &[subject, ("table", &table), ("count", &count)])
        })
        .collect()
}

/// The table lost-columns note for a layout or master part, naming the part.
fn part_table_lost_notes(part: &str, lost: &[(usize, usize)]) -> Vec<String> {
    let part = crate::support::sentence_value(part.to_owned());
    lost_column_notes("note_part_table_columns_left_out", ("part", &part), lost)
}

/// The diagram a `dgm:relIds` element names, and its cached read: a reference that resolves to no
/// part, or to a part not yet read, is lost.
fn diagram_at(
    id: Option<String>,
    resolve: impl FnOnce(&str) -> Option<String>,
    cache: &DiagramCache,
) -> (Option<String>, DiagramRead) {
    let part = id.and_then(|id| resolve(&id));
    let read = part
        .as_deref()
        .and_then(|part| cache.get(part))
        .cloned()
        .unwrap_or(DiagramRead::Lost);
    (part, read)
}

/// The lines one diagram prints where it sits: its heading and indented node lines, or the mark
/// naming its loss.
fn diagram_section_lines(diagram: &DiagramRead) -> Vec<String> {
    let marks = diagram_marks();
    match diagram {
        DiagramRead::Lost => vec![marks.diagram_text_lost.clone()],
        DiagramRead::Malformed(line) => vec![line.clone()],
        DiagramRead::Text { lines: nodes } => {
            let mut lines = vec![marks.diagram_text.clone()];
            lines.extend(nodes.iter().map(|node| format!("  {node}")));
            lines
        }
    }
}

/// Append the sections a part's diagrams print, in the order the part presents them.
fn push_diagram_lines<'a>(
    lines: &mut Vec<String>,
    diagrams: impl IntoIterator<Item = &'a DiagramRead>,
) {
    for diagram in diagrams {
        lines.extend(diagram_section_lines(diagram));
    }
}

/// The diagram part whose text `read` delivered, so the census does not count it as not shown.
fn diagram_described_part(part: Option<&str>, read: &DiagramRead) -> Option<String> {
    match (part, read) {
        (Some(part), DiagramRead::Text { lines }) if !lines.is_empty() => Some(part.to_owned()),
        _ => None,
    }
}

/// The diagram parts in `pairs` whose text was delivered.
fn described_parts(pairs: &[(Option<String>, DiagramRead)]) -> Vec<String> {
    pairs
        .iter()
        .filter_map(|(part, read)| diagram_described_part(part.as_deref(), read))
        .collect()
}

/// The master part a layout's own relationships name, when it names one.
fn layout_master_part(part: &str, rels: &[Relationship]) -> Option<String> {
    rels.iter()
        .find(|rel| rel.kind.ends_with(REL_SLIDE_MASTER))
        .map(|rel| resolve_part(part_directory(part), &rel.target))
}

/// Read one layout or master part's text once: its non-prompt text, its tables read as tables, its
/// diagrams, the placeholders carrying fields, whether it hides the master's shapes, and the part's
/// relationships.
fn read_part_text<R: Read + Seek>(
    archive: &mut Package<R>,
    part: &str,
    element: &str,
    deck: &mut DeckRead,
    notes: &mut Vec<String>,
) -> (PartText, Vec<Relationship>) {
    let xml = match archive.read(part).unwrap_or(Entry::Unreadable) {
        Entry::Bytes(xml) => xml,
        Entry::Missing => return (PartText::default(), Vec::new()),
        Entry::Unreadable => {
            note_once(notes, crate::support::part_unreadable_note(part));
            return (PartText::default(), Vec::new());
        }
    };
    let rels = relationships_noted(archive, &rels_part_for(part), notes).or_default();
    if !has_root(&xml, element) {
        note_once(notes, crate::support::part_unreadable_note(part));
        return (PartText::default(), rels);
    }
    let text_result = {
        let mut no_pictures = Vec::new();
        let mut no_objects = HashSet::new();
        let mut media = SlideMedia {
            vector: &mut deck.vector,
            rels: Some(&rels),
            base: part_directory(part),
            notes,
            slide: 0,
            notes_slide: false,
            position: 0,
            pictures: &mut no_pictures,
            named_objects: &mut no_objects,
            content_types: &deck.content_types,
        };
        slide_text(&xml, |_, _| false, true, Some(&mut media))
    };
    let text = match text_result {
        Ok(text) => text,
        Err(reason) => {
            note_once(notes, part_malformed_note(part, &reason));
            return (PartText::default(), rels);
        }
    };
    if text.deep {
        note_once(notes, crate::support::too_deep_note(part));
    }
    let mut ending = Vec::new();
    crate::support::note_ending(&mut ending, part, text.cut, text.lost_chunk);
    for line in ending {
        note_once(notes, line);
    }
    if !text.lost.is_empty() {
        for line in part_table_lost_notes(part, &text.lost) {
            note_once(notes, line);
        }
    }
    let diagrams = slide_diagrams(
        archive,
        part_directory(part),
        &xml,
        Some(&rels),
        &mut deck.diagrams,
        notes,
    );
    (
        PartText {
            present: true,
            lines: text.lines,
            titles: text.titles,
            placeholders: text.placeholders,
            hides_master: !shows_master_shapes(&xml, element),
            diagrams,
        },
        rels,
    )
}

/// Read a master part once for the whole deck, memoized in the deck's master cache.
fn read_master_cached<R: Read + Seek>(
    archive: &mut Package<R>,
    part: &str,
    deck: &mut DeckRead,
    notes: &mut Vec<String>,
) -> Option<Rc<PartText>> {
    if !deck.masters.contains_key(part) {
        let (text, _rels) = read_part_text(archive, part, "sldMaster", deck, notes);
        deck.masters
            .insert(part.to_owned(), text.present.then(|| Rc::new(text)));
    }
    deck.masters.get(part).and_then(Clone::clone)
}

/// Read a layout part once for the whole deck, with its master's placeholder fields behind it.
/// `fallback_master` is the master the deck's layout list places the layout under, used when the
/// layout's own relationships do not name one.
fn read_layout_cached<R: Read + Seek>(
    archive: &mut Package<R>,
    part: &str,
    fallback_master: Option<&str>,
    deck: &mut DeckRead,
    notes: &mut Vec<String>,
) -> Option<Rc<LayoutRead>> {
    if !deck.layouts.contains_key(part) {
        let (text, rels) = read_part_text(archive, part, "sldLayout", deck, notes);
        let read = if text.present {
            let mut master_placeholders = Vec::new();
            if !text.hides_master {
                let master = layout_master_part(part, &rels)
                    .filter(|master| archive.holds(master))
                    .or_else(|| fallback_master.map(str::to_owned));
                if let Some(master) = master
                    && let Some(master_read) = read_master_cached(archive, &master, deck, notes)
                {
                    master_placeholders.clone_from(&master_read.placeholders);
                }
            }
            Some(Rc::new(LayoutRead {
                text,
                master_placeholders,
            }))
        } else {
            None
        };
        deck.layouts.insert(part.to_owned(), read);
    }
    deck.layouts.get(part).and_then(Clone::clone)
}

/// The lines one layout or master part prints: its own text and the diagram sections where its
/// diagrams sit.
fn part_block_lines(base: &[String], diagrams: &[(Option<String>, DiagramRead)]) -> Vec<String> {
    let mut lines = base.to_vec();
    push_diagram_lines(&mut lines, diagrams.iter().map(|(_, read)| read));
    lines
}

/// The lines one master part prints.
fn master_block_lines(read: &PartText) -> Vec<String> {
    part_block_lines(&read.lines, &read.diagrams)
}

/// The lines one layout part prints, including the mark that its master's shapes are hidden.
fn layout_block_lines(read: &LayoutRead) -> Vec<String> {
    let mut lines = part_block_lines(&read.text.lines, &read.text.diagrams);
    if read.text.hides_master {
        lines.insert(0, mark("pptx_master_shapes_hidden").to_owned());
    }
    lines
}

/// One layout or master part's delivered lines, in the order the reading prints them.
struct LayoutBlock<'a> {
    part: String,
    lines: Vec<String>,
    listed: Option<&'a crate::deck::Listed>,
    described: Vec<String>,
}

/// The layout and master parts a deck lists, each master once, then each layout in the master's own
/// layout order. A block whose part is present but empty is returned too; callers that print blocks
/// filter empty ones.
fn layout_blocks<'a, R: Read + Seek>(
    archive: &mut Package<R>,
    layouts: &'a [crate::deck::Listed],
    deck: &mut DeckRead,
    notes: &mut Vec<String>,
) -> Vec<LayoutBlock<'a>> {
    let mut blocks = Vec::new();
    let mut seen_masters: HashSet<String> = HashSet::new();
    for listed in layouts {
        if let Some(master) = listed.master.as_deref()
            && seen_masters.insert(master.to_owned())
            && let Some(read) = read_master_cached(archive, master, deck, notes)
        {
            let lines = master_block_lines(&read);
            blocks.push(LayoutBlock {
                part: master.to_owned(),
                lines,
                listed: None,
                described: described_parts(&read.diagrams),
            });
        }
        if let Some(read) =
            read_layout_cached(archive, &listed.part, listed.master.as_deref(), deck, notes)
        {
            let lines = layout_block_lines(&read);
            blocks.push(LayoutBlock {
                part: listed.part.clone(),
                lines,
                listed: Some(listed),
                described: described_parts(&read.text.diagrams),
            });
        }
    }
    blocks
}

/// The header one layout or master block prints.
fn layout_block_header(listed: Option<&crate::deck::Listed>) -> String {
    match listed {
        Some(listed) => note(
            "pptx_layout_text_header",
            &[
                ("position", &listed.position.to_string()),
                ("name", listed.display_name()),
            ],
        ),
        None => mark("pptx_master_header").to_owned(),
    }
}

/// The layout and master text blocks a deck carries before its slides: each master once, then each
/// layout in the master's own layout order, with the placeholders' prompt text skipped.
fn layout_text_blocks<R: Read + Seek>(
    archive: &mut Package<R>,
    layouts: &[crate::deck::Listed],
    deck: &mut DeckRead,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let mut text = Vec::new();
    for block in layout_blocks(archive, layouts, deck, notes) {
        deck.described.extend(block.described);
        push_layout_text(&mut text, &layout_block_header(block.listed), &block.lines);
    }
    text
}

/// Add one header-and-indented-lines block when it has lines: the reading's layout and master
/// blocks and the refusal derivation's copy of them both take this shape.
fn push_layout_text(blocks: &mut Vec<String>, header: &str, lines: &[String]) {
    if !lines.is_empty() {
        blocks.push(text_lines(header, lines));
    }
}

/// Whether `name` is a direct XML part under `prefix`, not a relationships part or a nested one.
fn direct_xml_part(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| !rest.contains('/'))
        && crate::support::is_xml(name)
}

/// The text a reading delivered for a deck: each slide's diagram text, keyed by slide part, and
/// the deck's layout and master text.
#[derive(Default)]
pub(crate) struct PptxText {
    pub(crate) diagrams: HashMap<String, Vec<String>>,
    pub(crate) layouts: Vec<String>,
}

/// Derive the deck text a reading delivered, through the reading's own walk, so a refusal can only
/// name text a reading really showed. Best effort: a package that is not a presentation, or whose
/// bytes do not open, yields no text.
pub(crate) fn pptx_text(bytes: &[u8]) -> PptxText {
    let Ok(mut archive) = Package::open(bytes) else {
        return PptxText::default();
    };
    let presentation = archive
        .read(PRESENTATION)
        .unwrap_or(Entry::Unreadable)
        .bytes();
    // This helper answers text for a refusal rather than a reading, so a malformed part's note has
    // no answer to go to: the numbered slides stand as they do for the reading.
    let mut notes = Vec::new();
    let (presentation_rels, presentation_rels_xml) =
        relationships_noted_bytes(&mut archive, &rels_part_for(PRESENTATION), &mut notes);
    let presentation_rels = presentation_rels.or_default();
    let layouts = crate::deck::layouts(&mut Archive::seeded(
        &mut archive,
        presentation.as_deref(),
        presentation_rels_xml.as_deref(),
        &mut notes,
    ));
    let mut deck = DeckRead {
        diagrams: DiagramCache::default(),
        vector: VectorTexts::load(&mut archive, PPT_MEDIA_PREFIX),
        content_types: ContentTypes::load(&mut archive),
        masters: HashMap::new(),
        layouts: HashMap::new(),
        described: HashSet::new(),
    };
    let mut seen = HashSet::new();
    let mut layout_text = Vec::new();
    for block in layout_blocks(&mut archive, &layouts, &mut deck, &mut notes) {
        seen.insert(block.part);
        push_layout_text(
            &mut layout_text,
            &layout_block_header(block.listed),
            &block.lines,
        );
    }
    // A layout or master a slide names without the deck listing it still has delivered text when it
    // is present, so a find copied from it is named as layout or master text too.
    let mut unlisted_masters = Vec::new();
    let mut unlisted_layouts = Vec::new();
    for name in archive.names() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if direct_xml_part(&name, PPTX_SLIDE_MASTERS_PREFIX) {
            if let Some(read) = read_master_cached(&mut archive, &name, &mut deck, &mut notes) {
                unlisted_masters.extend(master_block_lines(&read));
            }
        } else if direct_xml_part(&name, PPTX_SLIDE_LAYOUTS_PREFIX)
            && let Some(read) = read_layout_cached(&mut archive, &name, None, &mut deck, &mut notes)
        {
            unlisted_layouts.extend(layout_block_lines(&read));
        }
    }
    push_layout_text(
        &mut layout_text,
        &layout_block_header(None),
        &unlisted_masters,
    );
    push_layout_text(
        &mut layout_text,
        mark("pptx_layouts_header"),
        &unlisted_layouts,
    );
    let mut diagrams = HashMap::new();
    if let Some(parts) = resolve_slide_parts(
        &mut archive,
        presentation.as_deref(),
        &presentation_rels,
        &mut notes,
    ) {
        for part in parts.into_iter().flatten() {
            let Some(xml) = archive.read(&part).unwrap_or(Entry::Unreadable).bytes() else {
                continue;
            };
            let rels = read_relationships(&mut archive, &rels_part_for(&part))
                .ok()
                .and_then(|declared| declared.entries);
            let shown: Vec<String> = slide_diagrams(
                &mut archive,
                part_directory(&part),
                &xml,
                rels.as_deref(),
                &mut deck.diagrams,
                &mut notes,
            )
            .into_iter()
            .filter_map(|(_, diagram)| match diagram {
                DiagramRead::Text { lines, .. } if !lines.is_empty() => Some(lines.join("\n")),
                _ => None,
            })
            .collect();
            if !shown.is_empty() {
                diagrams.insert(part, shown);
            }
        }
    }
    PptxText {
        diagrams,
        layouts: layout_text,
    }
}

/// Whether a slide placeholder names a layout placeholder: by `idx` when the slide states one, else
/// by title family, else by kind.
fn placeholder_named_by(slide: &PlaceholderKey, layout: &PlaceholderKey) -> bool {
    if let Some(idx) = slide.idx.as_deref() {
        return layout.idx.as_deref() == Some(idx);
    }
    if crate::deck::is_title(slide.kind.as_deref()) {
        return crate::deck::is_title(layout.kind.as_deref());
    }
    if layout.kind.is_none() || slide.kind.is_none() {
        return crate::deck::family(slide.kind.as_deref())
            .matches(crate::deck::family(layout.kind.as_deref()));
    }
    layout.kind == slide.kind
}

/// Whether a layout placeholder serves a master placeholder of `kind`.
fn placeholder_serves(layout: &PlaceholderKey, kind: Option<&str>) -> bool {
    crate::deck::family(kind).matches(crate::deck::family(layout.kind.as_deref()))
}

/// The mark a slide with no text of its own states for a field its layout or master keeps: its
/// slide number, or the field it carries. A placeholder the slide or layout overrides is not shown,
/// and a master's placeholder is not shown when the layout or slide states one of its family.
fn inherited_field_mark(
    layout: Option<&LayoutRead>,
    slide_placeholders: &[PlaceholderFields],
    slide_hides_master: bool,
) -> Option<String> {
    let layout = layout?;
    let mut fields: Vec<&str> = Vec::new();
    for placeholder in &layout.text.placeholders {
        if placeholder.fields.is_empty()
            || slide_placeholders
                .iter()
                .any(|slide| placeholder_named_by(&slide.key, &placeholder.key))
        {
            continue;
        }
        fields.extend(placeholder.fields.iter().map(String::as_str));
    }
    if !slide_hides_master && !layout.text.hides_master {
        for placeholder in &layout.master_placeholders {
            if placeholder.fields.is_empty()
                || layout
                    .text
                    .placeholders
                    .iter()
                    .any(|layout| placeholder_serves(&layout.key, placeholder.key.kind.as_deref()))
                || slide_placeholders
                    .iter()
                    .any(|slide| placeholder_serves(&slide.key, placeholder.key.kind.as_deref()))
            {
                continue;
            }
            fields.extend(placeholder.fields.iter().map(String::as_str));
        }
    }
    if fields.is_empty() {
        return None;
    }
    Some(
        if fields.contains(&"slidenum") {
            mark("pptx_slide_number_from_layout")
        } else {
            mark("pptx_field_from_layout")
        }
        .to_owned(),
    )
}

/// What reading one diagram on a slide produced.
#[derive(Clone)]
enum DiagramRead {
    /// The visible text of the diagram's data model, in the model's own order.
    Text { lines: Vec<String> },
    /// The diagram's data could not be read: its text is lost, and the slide says so.
    Lost,
    /// The diagram's part states a declaration that cannot be unescaped, with the line naming the
    /// part and the fault: the part is named rather than reported as a diagram with no text.
    Malformed(String),
}

/// The text a deck's diagram data parts were read as, keyed by part: a deck that shows
/// one diagram on several slides reads its part once, like its layouts.
#[derive(Default)]
struct DiagramCache(HashMap<String, DiagramRead>);

impl DiagramCache {
    /// Load every diagram data part `rels` references, so a Word document or a workbook prints a
    /// diagram's text where it sits without reading a part twice.
    fn load_rels<A: PartSource>(
        &mut self,
        archive: &mut A,
        rels: &[Relationship],
        base: &str,
        notes: &mut Vec<String>,
    ) {
        for rel in rels.iter().filter(|rel| rel.kind.ends_with("/diagramData")) {
            let part = resolve_part(base, &rel.target);
            self.read(archive, &part, notes);
        }
    }

    /// The diagram read for `part`, when the parts loaded so far include it.
    fn get(&self, part: &str) -> Option<&DiagramRead> {
        self.0.get(part)
    }

    /// The text of one diagram's data part, read on first use: `Lost` for a part
    /// the package does not hold or one [`diagram_text_lines`] cannot read. A part cut short
    /// delivers the text it reached and names the cut with the part; the cached drawing part the
    /// data part's relationships name is checked too, so a cut or malformed drawing is named here
    /// as the page view names it.
    fn read<A: PartSource>(
        &mut self,
        archive: &mut A,
        part: &str,
        notes: &mut Vec<String>,
    ) -> DiagramRead {
        if let Some(read) = self.0.get(part) {
            return read.clone();
        }
        let read = match archive.read(part) {
            Entry::Bytes(xml) => {
                note_drawing_losses(archive, part, notes);
                match diagram_text_lines(&xml) {
                    Ok(Some(DiagramWalk {
                        lines,
                        part: is_part,
                        cut,
                        lost_chunk,
                    })) => {
                        crate::support::note_ending(notes, part, cut, lost_chunk);
                        if is_part && !(cut && lines.is_empty()) {
                            DiagramRead::Text { lines }
                        } else {
                            DiagramRead::Lost
                        }
                    }
                    Ok(None) => DiagramRead::Lost,
                    Err(fault) => DiagramRead::Malformed(part_note(part, &fault)),
                }
            }
            Entry::Missing | Entry::Unreadable => DiagramRead::Lost,
        };
        self.0.insert(part.to_owned(), read.clone());
        read
    }
}

/// Note the loss a diagram data part's cached drawing part states, when the data part's
/// relationships name one: a drawing part the package cannot read whole is named with its part, as
/// the page view names it when it draws the cached drawing.
fn note_drawing_losses<A: PartSource>(archive: &mut A, data: &str, notes: &mut Vec<String>) {
    let rels_part = rels_part_for(data);
    let Some(declared) =
        crate::package::rels::reported(read_relationships(archive, &rels_part), &rels_part, notes)
    else {
        return;
    };
    let entries = declared.entries.unwrap_or_default();
    let Some(drawing) =
        crate::package::rels::target_where(&entries, part_directory(data), |kind| {
            kind.ends_with("/diagramDrawing")
        })
    else {
        return;
    };
    match archive.read(&drawing) {
        Entry::Bytes(xml) => {
            if let Some(line) = crate::support::scan_part(&drawing, &xml) {
                notes.push(line);
            }
        }
        Entry::Unreadable => notes.push(crate::support::part_unreadable_note(&drawing)),
        Entry::Missing => {}
    }
}

/// The diagrams a slide shows, in the order its shapes present them, read from
/// their data parts through the relationships the slide part declares, targets resolved
/// against `base` and text taken from `cache`, so a part shown on several slides is
/// parsed once.
///
/// Every diagram is read once per slide: a data part a slide refers to several times
/// yields one section.
fn slide_diagrams<R: Read + Seek>(
    archive: &mut Package<R>,
    base: &str,
    xml: &[u8],
    rels: Option<&[Relationship]>,
    cache: &mut DiagramCache,
    notes: &mut Vec<String>,
) -> Vec<(Option<String>, DiagramRead)> {
    let ids = diagram_ids(xml);
    if ids.is_empty() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut diagrams = Vec::new();
    for id in ids {
        // No reference to resolve and nothing to dedupe on: the frame keeps its section, lost.
        let Some(id) = id else {
            diagrams.push((None, DiagramRead::Lost));
            continue;
        };
        let part = rels.and_then(|rels| {
            rels.iter()
                .find(|rel| rel.id == id)
                .map(|rel| resolve_part(base, &rel.target))
        });
        // Dedupe on the resolved part (never across slides, which read the same diagram with
        // their own block); an id nothing resolves keeps its own section.
        let key = part.clone().unwrap_or_else(|| format!("#{id}"));
        if !seen.insert(key) {
            continue;
        }
        let read = match &part {
            Some(part) => cache.read(archive, part, notes),
            None => DiagramRead::Lost,
        };
        diagrams.push((part, read));
    }
    diagrams
}

/// The `r:dm` references a part's `dgm:relIds` state, reading one `mc:AlternateContent` branch
/// once: its first choice, or its fallback when it states no choice.
fn diagram_ids(xml: &[u8]) -> Vec<Option<String>> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut alternates = Alternates::first_choice();
    let mut ids = Vec::new();
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => continue,
            Step::Cut | Step::Malformed(_) => break,
        };
        if scopes.advance(&event).is_err() {
            break;
        }
        let mut skip = false;
        if let Event::Start(start) = &event {
            skip = alternates.start(start, &scopes);
        }
        if skip {
            if let Ok((_, _)) = skip_subtree(&mut reader, &mut buffer, &mut scopes) {
                buffer.clear();
                continue;
            }
            break;
        }
        match &event {
            Event::Start(start) | Event::Empty(start) => {
                if let (Some("dgm"), "relIds") = (
                    scopes.namespace(start.name().as_ref()),
                    start.local_name().as_ref(),
                ) {
                    ids.push(attr(&scopes, start, "r:dm"));
                }
            }
            Event::End(end) => alternates.end(end, &scopes),
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    ids
}

/// One open `<dgm:pt>` of a diagram's data model: whether it is an editor
/// placeholder, and the text read from it so far.
struct DiagramPoint {
    placeholder: bool,
    lines: Vec<String>,
}

/// What reading one diagram data part answered: its lines, whether it is a data model, whether the
/// part stopped short, and whether a chunk of it is not valid UTF-8. A cut part delivers what it
/// states, and the caller names the loss with the part.
struct DiagramWalk {
    lines: Vec<String>,
    part: bool,
    cut: bool,
    lost_chunk: bool,
}

/// The text a person sees in a diagram's data model: the `<dgm:t>` text of every
/// `<dgm:pt>` not flagged as an editor placeholder, flat, in document order (the
/// `dgm:cxn` structure is not reproduced). `Ok(None)` for a part that is not a diagram's data
/// model and states nothing — the slide states the loss — and `Err` with what stopped the walk — a
/// declaration in it cannot be unescaped, or it nests past the depth bound — so the caller names
/// the part with the fault. A part cut short delivers the text it reached and says so.
fn diagram_text_lines(xml: &[u8]) -> Result<Option<DiagramWalk>, crate::names::Fault> {
    let mut part = Part::new(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut points: Vec<DiagramPoint> = Vec::new();
    let mut runs = TextRuns::default();
    let mut scopes = Scopes::new();
    let mut lines = Vec::new();
    let mut stopped = false;
    let mut lost_chunk = false;
    loop {
        // A part cut inside a tag is a cut, not a malformed one: what was read before it stands, as
        // it does for a part that ends at an element boundary. Any other fault names the part.
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                lost_chunk = true;
                continue;
            }
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(crate::names::Fault::Malformed(reason));
            }
        };
        scopes.advance(&event)?;
        let ended = runs.note(&event, &scopes, false);
        match event {
            Event::Start(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("dgm"), "dataModel") => part.kind_seen(),
                (Some("dgm"), "pt") => {
                    // Text read before the point opened belongs to no node: it is discarded here.
                    runs.discard();
                    points.push(DiagramPoint {
                        placeholder: false,
                        lines: Vec::new(),
                    });
                }
                (Some("dgm"), "prSet") => mark_placeholder(&mut points, &event, &scopes),
                _ => {}
            },
            Event::Empty(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                // A self-closing `<dgm:dataModel/>` is a data model too.
                (Some("dgm"), "dataModel") => part.kind_seen(),
                (Some("dgm"), "prSet") => mark_placeholder(&mut points, &event, &scopes),
                _ => {}
            },
            Event::End(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("dgm")
                    && event.local_name().as_ref() == "pt"
                    && let Some(point) = points.pop()
                    && !point.placeholder
                {
                    lines.extend(point.lines);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if ended {
            // A paragraph read with no point open belongs to no node and must not leak onward.
            match points.last_mut() {
                Some(point) => runs.lines(&mut point.lines),
                None => runs.discard(),
            }
        }
        buffer.clear();
    }
    let cut = crate::support::cut_short(stopped, &scopes, lost_chunk);
    let is_part = part.is_the_part() && !blank(xml);
    if !is_part && !cut {
        return Ok(None);
    }
    Ok(Some(DiagramWalk {
        lines,
        part: is_part,
        cut,
        lost_chunk,
    }))
}

/// Mark the innermost open `<dgm:pt>` a placeholder from its `<dgm:prSet>`: the point's
/// last `prSet` decides, and its `phldr` is `"1"`/`"true"`. A `phldrT` alone is not that
/// flag — ECMA-376 gives a point with its own text both the hint and the flag, and the
/// text is what a person sees.
fn mark_placeholder(points: &mut [DiagramPoint], event: &BytesStart<'_>, scopes: &Scopes) {
    let Some(point) = points.last_mut() else {
        return;
    };
    point.placeholder = attr(scopes, event, "phldr")
        .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
}

/// One slide's content and state lines for its block.
struct SlideBlock<'a> {
    number: usize,
    hidden: bool,
    layout: Option<&'a crate::deck::Listed>,
    content: &'a SlideText,
    diagrams: &'a [DiagramRead],
    charts: &'a [String],
    hides_master: bool,
    inherited: Option<&'a str>,
}

/// One slide block: `Slide {n}:`, ` (hidden slide)` when hidden, then its layout line when the
/// deck lists the layout, the title lines, the body lines (a table printed where it sits), one
/// section per diagram (its `(diagram text)` heading over indented node lines, or the unreadable
/// mark) and one per chart, printed where it sits. A slide holding a diagram or chart thus never
/// reads `(no text)`, which [`text_block`] supplies only for a slide holding nothing at all.
fn slide_block(block: &SlideBlock<'_>) -> String {
    let marks = ppt_marks();
    let header = slide_header(block.number, block.hidden);
    let mut lines: Vec<String> = Vec::new();
    if let Some(layout) = block.layout {
        lines.push(note(
            "pptx_layout_line",
            &[
                ("position", &layout.position.to_string()),
                ("name", layout.display_name()),
            ],
        ));
    }
    if block.hides_master {
        lines.push(mark("pptx_master_shapes_hidden").to_owned());
    }
    lines.extend(
        block
            .content
            .title
            .iter()
            .map(|line| format!("{} {line}", marks.title)),
    );
    lines.extend(block.content.lines.iter().cloned());
    push_diagram_lines(&mut lines, block.diagrams);
    lines.extend(block.charts.iter().cloned());
    if let Some(line) = block.inherited {
        lines.push(line.to_owned());
    }
    // A slide that holds no text of its own says so whether or not it names a layout: the layout
    // line describes the slide, it is not text the slide holds. A slide showing a field its layout
    // keeps states that instead. With no line at all the block is the compact one-line form, which
    // `text_block` prints for an empty list.
    if block.content.title.is_empty()
        && block.content.lines.is_empty()
        && block.diagrams.is_empty()
        && block.charts.is_empty()
        && block.inherited.is_none()
        && !lines.is_empty()
    {
        lines.push(marks.no_text.clone());
    }
    text_block(&header, &marks.no_text, &lines)
}

/// One media entry's sniff result, kept so the media writer does not read the archive a second time.
enum MediaState {
    Missing,
    Unreadable,
    Declined(Vec<u8>),
    Bytes(crate::picture::Kind),
}

struct MediaEntry {
    name: String,
    state: MediaState,
}

/// The text a package's vector drawings carry, and the media entries the same walk saw. A part
/// whose bytes could not be decoded is kept as failed and named once, when an anchored drawing
/// first asks for it.
#[derive(Default)]
pub(crate) struct VectorTexts {
    texts: HashMap<String, crate::reading::vector::Text>,
    failed_noted: HashSet<String>,
    media: Vec<MediaEntry>,
}

impl VectorTexts {
    /// Read every media entry under `prefix` once, deciding its format by its bytes.
    pub(crate) fn load<A: PartSource>(archive: &mut A, prefix: &str) -> Self {
        let sniff_bytes = crate::vocabulary::vocabulary().reading.picture_sniff_bytes;
        let mut texts = HashMap::new();
        let mut media = Vec::new();
        for entry in archive
            .names()
            .into_iter()
            .filter(|name| name.starts_with(prefix))
        {
            let head = archive.read_head(&entry, sniff_bytes, |head| {
                matches!(
                    crate::picture::sniff(head),
                    crate::picture::Format::Svg
                        | crate::picture::Format::Emf
                        | crate::picture::Format::Wmf
                ) || crate::picture::xml_start(head)
            });
            let state = match head {
                Head::Bytes(bytes) => {
                    let format = crate::picture::sniff(&bytes);
                    if matches!(
                        format,
                        crate::picture::Format::Svg
                            | crate::picture::Format::Emf
                            | crate::picture::Format::Wmf
                    ) {
                        let text = crate::reading::vector::text(format, &bytes);
                        if !matches!(text, crate::reading::vector::Text::None) {
                            texts.insert(entry.clone(), text);
                        }
                    }
                    MediaState::Bytes(format.kind())
                }
                Head::Missing => MediaState::Missing,
                Head::Unreadable => MediaState::Unreadable,
                Head::Declined(head) => MediaState::Declined(head),
            };
            media.push(MediaEntry { name: entry, state });
        }
        Self {
            texts,
            failed_noted: HashSet::new(),
            media,
        }
    }

    /// Print one vector drawing's text where it sits: its mark, then one indented line per text
    /// line.
    pub(crate) fn push(
        &mut self,
        part: &str,
        notes: &mut Vec<String>,
        lines: &mut Vec<String>,
    ) -> bool {
        match self.texts.get(part) {
            Some(crate::reading::vector::Text::Lines(text)) => {
                lines.push(mark("drawing_text").to_owned());
                lines.extend(text.iter().map(|line| format!("  {line}")));
                true
            }
            Some(crate::reading::vector::Text::Failed) => {
                if self.failed_noted.insert(part.to_owned()) {
                    let part = crate::support::sentence_value(part.to_owned());
                    notes.push(note("note_drawing_text_failed", &[("part", &part)]));
                }
                false
            }
            _ => false,
        }
    }
}

/// What a package's media part is as far as its file name says: a picture this pipeline
/// converts or does not, or one of the kinds the report names. Calling a video or drawing
/// an unconvertible image would report a loss the file does not hold.
pub(crate) enum PackageMedia {
    /// A picture this pipeline does not convert: counted with its reason in
    /// [`SkippedImages`] rather than named by kind of its own, because that is what
    /// it is. The formats the pipeline does convert never reach here —
    /// [`deliver_pictures`] writes those out first.
    Image,
    /// Content of a kind the report names as what it is.
    Unshown(UnshownKind),
}

/// [`PackageMedia`] for one media part's file name. A name of no recognized kind
/// is `Media` rather than an image: a package calling an unknown thing a media
/// part says no more about it than that, and the report repeats no more.
pub(crate) fn package_media(file_name: &str) -> PackageMedia {
    let path = Path::new(file_name);
    if crate::picture::is_drawing_name(file_name) {
        PackageMedia::Unshown(UnshownKind::Drawing)
    } else if crate::picture::is_picture_name(file_name) {
        PackageMedia::Image
    } else if crate::support::is_video_extension(path) {
        PackageMedia::Unshown(UnshownKind::Video)
    } else if crate::support::has_extension(path, EMBEDDED_AUDIO_EXTENSIONS) {
        PackageMedia::Unshown(UnshownKind::Audio)
    } else {
        PackageMedia::Unshown(UnshownKind::Media)
    }
}

/// The identity of one visible picture: its part and the crop, rotation and flip a placement
/// states. Placements stating the same result share one delivered file.
#[derive(Clone, Hash, PartialEq, Eq)]
struct PictureKey {
    part: String,
    crop: Option<[u64; 4]>,
    rotation: u64,
    flip_h: bool,
    flip_v: bool,
}

impl PictureKey {
    fn of(placement: &Placement) -> Self {
        let rotation = placement.transform.rotation_deg.rem_euclid(360.0);
        // Normalise -0.0 to 0.0 so a stated "-0" and an omitted rotation share one key.
        let rotation = if rotation == 0.0 { 0.0 } else { rotation };
        Self {
            part: placement.part.clone(),
            crop: placement.crop.values.map(|values| values.map(f64::to_bits)),
            rotation: rotation.to_bits(),
            flip_h: placement.transform.flip_h,
            flip_v: placement.transform.flip_v,
        }
    }
}

/// One delivered file and whether it is the part as held rather than the placement's transform.
struct Delivered {
    name: String,
    degraded: bool,
}

/// Why a placement's crop or orientation could not be applied.
#[derive(Clone, Copy)]
enum HeldFailure {
    InvalidCrop,
    Capped,
    FailedCrop,
}

/// What transforming one placement produced.
enum Prepared {
    /// The transformed picture, ready to write.
    Image {
        bytes: Vec<u8>,
        format: crate::picture::Format,
    },
    /// The crop or orientation could not be applied, so the picture is delivered as the part holds
    /// it.
    Unchanged { failure: HeldFailure },
    /// The picture could not be delivered at all.
    Failed(SkipReason),
}

/// The state one package's picture delivery carries across its placements.
struct PictureSink<'a> {
    out_dir: &'a Path,
    skipped: &'a mut SkippedImages,
    unshown: &'a mut Unshown,
    notes: &'a mut Vec<String>,
    next_suffix: HashMap<String, u32>,
    counted: HashSet<String>,
    crop_failed_noted: HashSet<String>,
    crop_decodes: usize,
    crop_decode_max: usize,
    delivered: HashMap<PictureKey, Delivered>,
    failed: HashSet<PictureKey>,
    images: Vec<PathBuf>,
    statements: Vec<String>,
}

impl PictureSink<'_> {
    /// Count one unreadable media part once, however many places name it.
    fn count_unreadable(&mut self, part: &str, file_name: &str) {
        if self.counted.insert(part.to_owned()) {
            media_unreadable(file_name, self.skipped, self.unshown);
        }
    }

    /// Count one non-raster media part once, however many places name it.
    fn count_media(&mut self, part: &str, file_name: &str, kind: crate::picture::Kind) {
        if self.counted.insert(part.to_owned()) {
            count_media(file_name, kind, self.skipped, self.unshown);
        }
    }

    /// Deliver one picture as its bytes stand.
    fn deliver_raw(&mut self, file_name: &str, content: &[u8]) -> Option<PathBuf> {
        crate::reading::deliver_picture(
            self.out_dir,
            file_name,
            content,
            &mut self.next_suffix,
            self.skipped,
            self.unshown,
            self.notes,
        )
    }

    /// Name one delivered file's crop or orientation failure, once per file.
    fn note_held_failure(&mut self, name: &str, failure: HeldFailure) {
        if self.crop_failed_noted.insert(name.to_owned()) {
            match failure {
                HeldFailure::Capped => self.notes.push(note(
                    "note_crop_decode_capped",
                    &[("name", name), ("max", &self.crop_decode_max.to_string())],
                )),
                HeldFailure::InvalidCrop | HeldFailure::FailedCrop => self
                    .notes
                    .push(note("note_picture_crop_failed", &[("name", name)])),
            }
        }
    }

    /// Record one delivered picture and its place statement, returning the name it was written
    /// under.
    fn record_delivered(
        &mut self,
        key: PictureKey,
        path: PathBuf,
        placement: &Placement,
    ) -> String {
        let name = written_name(&path);
        self.delivered.insert(
            key,
            Delivered {
                name: name.clone(),
                degraded: false,
            },
        );
        self.images.push(path);
        self.statements
            .push(crate::reading::pictures::statement_line(&name, placement));
        name
    }

    /// Record a placement's degraded alias to an already-delivered as-held file.
    fn record_degraded(&mut self, requested: &PictureKey, effective: &PictureKey, name: &str) {
        if requested != effective {
            self.delivered.insert(
                requested.clone(),
                Delivered {
                    name: name.to_owned(),
                    degraded: true,
                },
            );
        }
    }

    /// Deliver one placement as the part holds it, sharing an already-delivered as-held result,
    /// naming its failure once, and recording the placement's degraded result.
    fn deliver_held(
        &mut self,
        requested: &PictureKey,
        placement: &Placement,
        content: &[u8],
        file_name: &str,
        failure: HeldFailure,
    ) {
        let effective = placement.held();
        let key = PictureKey::of(&effective);
        if let Some(delivered) = self.delivered.get(&key) {
            let name = delivered.name.clone();
            self.record_degraded(requested, &key, &name);
            self.note_held_failure(&name, failure);
            self.statements
                .push(crate::reading::pictures::statement_line(&name, &effective));
            return;
        }
        if self.failed.contains(&key) {
            self.failed.insert(requested.clone());
            return;
        }
        let Some(path) = self.deliver_raw(file_name, content) else {
            self.failed.insert(key);
            self.failed.insert(requested.clone());
            return;
        };
        let name = self.record_delivered(key.clone(), path, &effective);
        self.record_degraded(requested, &key, &name);
        self.note_held_failure(&name, failure);
    }

    /// Deliver one placement, sharing an already-delivered result or counting why it could not be
    /// delivered.
    fn deliver_placement<R: Read + Seek>(
        &mut self,
        archive: &mut Package<R>,
        by_name: &HashMap<&str, &MediaEntry>,
        placement: &Placement,
    ) {
        let file_name =
            crate::support::neutralized_name(crate::support::file_name_or_path(&placement.part));
        let requested = if placement.crop.invalid {
            PictureKey::of(&placement.held())
        } else {
            PictureKey::of(placement)
        };
        let delivered = self
            .delivered
            .get(&requested)
            .map(|delivered| (delivered.name.clone(), delivered.degraded));
        if let Some((name, degraded)) = delivered {
            if placement.crop.invalid {
                self.note_held_failure(&name, HeldFailure::InvalidCrop);
            }
            let effective = if degraded || placement.crop.invalid {
                placement.held()
            } else {
                placement.clone()
            };
            self.statements
                .push(crate::reading::pictures::statement_line(&name, &effective));
            return;
        }
        if self.failed.contains(&requested) || self.counted.contains(&placement.part) {
            return;
        }
        let (kind, read) = match by_name.get(placement.part.as_str()) {
            Some(entry) => match &entry.state {
                MediaState::Missing | MediaState::Unreadable => {
                    self.count_unreadable(&placement.part, &file_name);
                    return;
                }
                MediaState::Declined(head) => (crate::picture::sniff(head).kind(), None),
                MediaState::Bytes(kind) => (*kind, None),
            },
            None => match archive.read(&placement.part).unwrap_or(Entry::Unreadable) {
                Entry::Bytes(bytes) => (crate::picture::sniff(&bytes).kind(), Some(bytes)),
                Entry::Missing | Entry::Unreadable => {
                    self.count_unreadable(&placement.part, &file_name);
                    return;
                }
            },
        };
        if !matches!(kind, crate::picture::Kind::Raster(_)) {
            self.count_media(&placement.part, &file_name, kind);
            return;
        }
        let content = match read {
            Some(content) => content,
            None => match archive.read(&placement.part).unwrap_or(Entry::Unreadable) {
                Entry::Bytes(content) => content,
                Entry::Missing | Entry::Unreadable => {
                    self.count_unreadable(&placement.part, &file_name);
                    return;
                }
            },
        };
        if !placement.crop.stated() && placement.transform.identity() {
            if let Some(path) = self.deliver_raw(&file_name, &content) {
                self.record_delivered(requested, path, placement);
            } else {
                self.failed.insert(requested);
            }
            return;
        }
        match self.prepare(&content, placement) {
            Prepared::Image { bytes, format } => {
                let base = crate::reading::delivered_picture_name(&file_name, format);
                ensure_out_dir(self.out_dir);
                let Some(path) = write_picture(
                    self.out_dir,
                    &base,
                    &bytes,
                    &mut self.next_suffix,
                    self.skipped,
                ) else {
                    self.failed.insert(requested);
                    return;
                };
                self.record_delivered(requested, path, placement);
            }
            Prepared::Unchanged { failure } => {
                self.deliver_held(&requested, placement, &content, &file_name, failure);
            }
            Prepared::Failed(reason) => {
                if self.failed.insert(requested) {
                    self.skipped.add(reason);
                }
            }
        }
    }

    /// Apply one placement's crop and transform within the reading's raster bounds.
    fn prepare(&mut self, content: &[u8], placement: &Placement) -> Prepared {
        if placement.crop.invalid {
            return Prepared::Unchanged {
                failure: HeldFailure::InvalidCrop,
            };
        }
        let crop_stated = placement.crop.values.is_some();
        let transform_needed = crop_stated || !placement.transform.identity();
        if transform_needed && self.crop_decodes >= self.crop_decode_max {
            return Prepared::Unchanged {
                failure: HeldFailure::Capped,
            };
        }
        if transform_needed {
            self.crop_decodes += 1;
        }
        let decoded = match crate::picture::decode(content) {
            Ok(decoded) => decoded,
            Err(reason) => {
                if crop_stated {
                    return Prepared::Unchanged {
                        failure: HeldFailure::FailedCrop,
                    };
                }
                return Prepared::Failed(SkipReason::from(reason));
            }
        };
        let Some((image, cropped)) = crate::reading::pictures::transform_image(
            decoded.image,
            &placement.crop,
            &placement.transform,
        ) else {
            return Prepared::Failed(SkipReason::Oversized);
        };
        if crop_stated && !cropped {
            return Prepared::Unchanged {
                failure: HeldFailure::FailedCrop,
            };
        }
        let part_format = crate::picture::sniff(content);
        match crate::reading::pictures::encode_as(&image, part_format) {
            Some((bytes, format)) => Prepared::Image { bytes, format },
            None => Prepared::Failed(SkipReason::Failed),
        }
    }
}

/// Deliver every picture the package holds: the placed ones in the order a reader meets them, each
/// place statement naming the file it describes, and the media parts no place references after
/// them, stated as belonging to no place. A placement stating the same visible result shares one
/// delivered picture; a crop that cannot be applied is named and delivered as the part holds it.
pub(crate) fn deliver_pictures<R: Read + Seek>(
    archive: &mut Package<R>,
    media: &VectorTexts,
    placements: &[Placement],
    out_dir: &Path,
    skipped: &mut SkippedImages,
    unshown: &mut Unshown,
    notes: &mut Vec<String>,
) -> (Vec<PathBuf>, Vec<String>) {
    let mut referenced: HashSet<&str> = HashSet::new();
    let crop_decode_max = crate::vocabulary::vocabulary().reading.crop_decode_max;
    let mut sink = PictureSink {
        out_dir,
        skipped,
        unshown,
        notes,
        next_suffix: HashMap::new(),
        counted: HashSet::new(),
        crop_failed_noted: HashSet::new(),
        crop_decodes: 0,
        crop_decode_max,
        delivered: HashMap::new(),
        failed: HashSet::new(),
        images: Vec::new(),
        statements: Vec::new(),
    };
    let by_name: HashMap<&str, &MediaEntry> = media
        .media
        .iter()
        .map(|entry| (entry.name.as_str(), entry))
        .collect();
    for placement in placements {
        referenced.insert(placement.part.as_str());
        sink.deliver_placement(archive, &by_name, placement);
    }
    for entry in &media.media {
        if referenced.contains(entry.name.as_str()) {
            continue;
        }
        // Only the entry's file name is used: a crafted `../..` entry must
        // never escape `out_dir`.
        let file_name =
            crate::support::neutralized_name(crate::support::file_name_or_path(&entry.name));
        let kind = match &entry.state {
            MediaState::Missing | MediaState::Unreadable => {
                sink.count_unreadable(&entry.name, &file_name);
                continue;
            }
            MediaState::Declined(head) => crate::picture::sniff(head).kind(),
            MediaState::Bytes(kind) => *kind,
        };
        if matches!(kind, crate::picture::Kind::Raster(_)) {
            let content = match archive.read(&entry.name).unwrap_or(Entry::Unreadable) {
                Entry::Bytes(content) => content,
                Entry::Missing | Entry::Unreadable => {
                    sink.count_unreadable(&entry.name, &file_name);
                    continue;
                }
            };
            if let Some(path) = sink.deliver_raw(&file_name, &content) {
                let name = written_name(&path);
                let placement = Placement::new(entry.name.clone(), Place::None);
                sink.statements
                    .push(crate::reading::pictures::statement_line(&name, &placement));
                sink.images.push(path);
            }
        } else {
            sink.count_media(&entry.name, &file_name, kind);
        }
    }
    (sink.images, sink.statements)
}

/// The name a delivered picture was written under.
fn written_name(path: &Path) -> String {
    path.file_name()
        .expect("a written picture path names its file")
        .to_string_lossy()
        .into_owned()
}

/// Count a media entry whose bytes could not be read: a verbatim picture is a failed write, and
/// every other part is counted by what its name says it is.
fn media_unreadable(file_name: &str, skipped: &mut SkippedImages, unshown: &mut Unshown) {
    tracing::warn!(%file_name, "document: failed to read embedded image");
    if crate::picture::is_verbatim_name(file_name) {
        skipped.add(SkipReason::Failed);
    } else {
        match package_media(file_name) {
            PackageMedia::Image => skipped.add(SkipReason::Unsupported),
            PackageMedia::Unshown(kind) => unshown.add(kind, 1),
        }
    }
}

/// Count a part whose bytes are not a raster this crate delivers: a drawing, a format with no
/// decoder, or a media part the name classifies.
pub(crate) fn count_media(
    file_name: &str,
    kind: crate::picture::Kind,
    skipped: &mut SkippedImages,
    unshown: &mut Unshown,
) {
    match kind {
        crate::picture::Kind::Drawing(_) => unshown.add(UnshownKind::Drawing, 1),
        crate::picture::Kind::Undecodable(_) => skipped.add(SkipReason::Unsupported),
        _ => match package_media(file_name) {
            PackageMedia::Image => skipped.add(SkipReason::Unsupported),
            PackageMedia::Unshown(kind) => unshown.add(kind, 1),
        },
    }
}

/// Count the chart parts under `prefix` (`chart<N>.xml`, modern `chartEx<N>.xml`) less
/// the ones a chart sheet draws and the ones a reading described: a chart whose content
/// was printed where it sits is not a loss. An undescribed part is still counted.
fn count_chart_parts<R: Read + Seek>(
    archive: &Package<R>,
    prefix: &str,
    chart_sheets: Option<&HashSet<String>>,
    described: &HashSet<String>,
) -> usize {
    archive
        .names()
        .into_iter()
        .filter(|name| {
            is_chart_part(name, prefix)
                && !chart_sheets.is_some_and(|sheets| sheets.contains(name.as_str()))
                && !described.contains(name.as_str())
        })
        .count()
}

/// Whether `name` is a chart part one predicate for both the census and the scan for a
/// chart's companion parts, so the two cannot disagree.
pub(crate) fn is_chart_part(name: &str, prefix: &str) -> bool {
    is_numbered_part(name, prefix, "chart") || is_numbered_part(name, prefix, "chartEx")
}

/// Whether `name` is a `<stem><N>.xml` part — numbered parts a reading names by count.
/// A non-numeric remainder (`charts/colors1.xml`) is another kind of part.
pub(crate) fn is_numbered_part(name: &str, prefix: &str, stem: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(".xml"))
        .and_then(|rest| rest.strip_prefix(stem))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `name` is a diagram data part under `prefix`, numbered or not.
pub(crate) fn is_diagram_data_part(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(".xml"))
        .is_some_and(|rest| rest.starts_with("data") && !rest.contains('/'))
}

/// The parts a package keeps in one of its directories (`embeddings/`) that are parts of
/// their own: a directory entry or a relationships part only places one.
fn parts_under<R: Read + Seek>(archive: &Package<R>, prefix: &str) -> Vec<String> {
    archive
        .names()
        .into_iter()
        .filter(|name| {
            name.starts_with(prefix) && !name.ends_with('/') && !name.contains("/_rels/")
        })
        .collect()
}

/// How many of a package's `embedded` parts a chart keeps beside itself, read from the
/// chart's own relationships (never supposed from a name). Only a part the census counted
/// is taken, so a relationship to a part the package lacks takes nothing out.
fn chart_data_parts<R: Read + Seek>(
    archive: &mut Package<R>,
    charts: &str,
    embedded: &[String],
    notes: &mut Vec<String>,
) -> usize {
    let chart_parts: Vec<String> = archive
        .names()
        .into_iter()
        .filter(|name| is_chart_part(name, charts))
        .collect();
    let counted: HashSet<&str> = embedded.iter().map(String::as_str).collect();
    let mut data_parts: HashSet<String> = HashSet::new();
    for part in chart_parts {
        let rels_part = rels_part_for(&part);
        let Some(declared) = crate::package::rels::reported(
            read_relationships(archive, &rels_part),
            &rels_part,
            notes,
        ) else {
            continue;
        };
        for rel in declared.entries.unwrap_or_default() {
            let target = resolve_part(part_directory(&part), &rel.target);
            if counted.contains(target.as_str()) {
                data_parts.insert(target);
            }
        }
    }
    data_parts.len()
}

/// Resolve a relationship id against `rels` and the part's directory, when both name a part.
pub(crate) fn relationship_part(
    rels: Option<&[Relationship]>,
    base: &str,
    rel_id: Option<&str>,
) -> Option<String> {
    let id = rel_id?;
    let rel = rels?.iter().find(|rel| rel.id == id)?;
    Some(resolve_part(base, &rel.target))
}

/// Name one embedded object whose part a relationship id names, resolving it against `rels` and
/// `base`.
pub(crate) fn named_object_at(
    attrs: &OleAttrs,
    fragment: bool,
    rels: Option<&[Relationship]>,
    base: &str,
    content_types: &ContentTypes,
    named_objects: &mut HashSet<String>,
    cell: Option<&str>,
) -> String {
    let part = relationship_part(rels, base, attrs.rel_id.as_deref());
    named_object_line(
        attrs,
        fragment,
        part.as_deref(),
        content_types,
        named_objects,
        cell,
    )
}

/// Name an embedded object where it sits and mark its part as named: the program or part content
/// type it states, an included fragment, or a control.
pub(crate) fn named_object_line(
    attrs: &OleAttrs,
    fragment: bool,
    part: Option<&str>,
    content_types: &ContentTypes,
    named_objects: &mut HashSet<String>,
    cell: Option<&str>,
) -> String {
    let kind = object_kind(
        attrs.prog_id.as_deref(),
        attrs.control,
        fragment,
        part,
        content_types,
    );
    if let Some(part) = part {
        named_objects.insert(part.to_owned());
    }
    object_line(&kind, cell)
}

/// The line naming an embedded object, anchored at a cell when it has one.
fn object_line(kind: &str, cell: Option<&str>) -> String {
    match cell {
        Some(cell) => note("object_line_anchored", &[("kind", kind), ("cell", cell)]),
        None => note("object_line", &[("kind", kind)]),
    }
}

/// The line naming one ActiveX control where it sits, resolving the part its relationship names.
pub(crate) fn control_object_line(
    elem: &BytesStart<'_>,
    scopes: &Scopes,
    rels: Option<&[Relationship]>,
    base: &str,
    content_types: &ContentTypes,
    named_objects: &mut HashSet<String>,
    cell: Option<&str>,
) -> String {
    let attrs = OleAttrs {
        prog_id: None,
        control: true,
        rel_id: attr(scopes, elem, "r:id"),
    };
    named_object_at(
        &attrs,
        false,
        rels,
        base,
        content_types,
        named_objects,
        cell,
    )
}

/// The identifier an embedded object is named by: the program that owns it where the object states
/// one, the embedded part's own content type where the object names only the generic container or
/// nothing, and never a bare uninformative word. A control is named as a control and a document
/// fragment included by reference as an included fragment.
fn object_kind(
    prog_id: Option<&str>,
    control: bool,
    fragment: bool,
    part: Option<&str>,
    content_types: &crate::package::content_types::ContentTypes,
) -> String {
    if control {
        return mark("object_kind_control").to_owned();
    }
    if fragment {
        return mark("object_kind_fragment").to_owned();
    }
    if let Some(prog_id) = prog_id.map(str::trim).filter(|value| !value.is_empty())
        && !is_generic_object_name(prog_id)
    {
        return one_line(prog_id.to_owned());
    }
    if let Some(part) = part {
        if let Some(content_type) = content_types.of_part(part)
            && !content_type.is_empty()
            && !is_generic_content_type(content_type)
        {
            return one_line(content_type.to_owned());
        }
        if let Some(extension) = std::path::Path::new(part)
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| !extension.is_empty() && !is_uninformative_extension(extension))
        {
            return one_line(extension.to_owned());
        }
    }
    mark("object_kind_embedded").to_owned()
}

fn is_uninformative_extension(extension: &str) -> bool {
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "bin" | "dat" | "tmp" | "ole" | "object" | "package" | "unknown" | "none"
    )
}

fn is_generic_object_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "package" | "ole" | "oleobject" | "object" | "unknown" | "none"
    )
}

fn is_generic_content_type(content_type: &str) -> bool {
    let content_type = content_type.to_ascii_lowercase();
    content_type == "application/octet-stream" || content_type.ends_with(".oleobject")
}

/// The parts of one package that no reading opens, counted for the report: charts no
/// chart sheet draws and no reading described, the diagrams whose data parts sit under
/// `diagrams/`, and the `embeddings/` parts that are no other part's companion. Each
/// family passes its own directories, so the three arms cannot count one kind twice.
#[expect(
    clippy::too_many_arguments,
    reason = "the package census and the report sinks its findings land in"
)]
fn unopened_parts<R: Read + Seek>(
    archive: &mut Package<R>,
    charts: &str,
    diagrams: Option<&str>,
    embeddings: &str,
    chart_sheets: Option<&HashSet<String>>,
    described: &HashSet<String>,
    named_objects: &HashSet<String>,
    notes: &mut Vec<String>,
) -> Unshown {
    let mut unshown = Unshown::default();
    unshown.add(
        UnshownKind::Chart,
        count_chart_parts(archive, charts, chart_sheets, described),
    );
    if let Some(diagrams) = diagrams {
        let counted = archive
            .names()
            .into_iter()
            .filter(|name| is_diagram_data_part(name, diagrams) && !described.contains(name))
            .count();
        unshown.add(UnshownKind::Diagram, counted);
    }
    let embedded = parts_under(archive, embeddings);
    // A chart's own data workbook is the chart's, not a part of its own, and an embedded object
    // named where it sits is no longer a loss: what is left of the counted parts is what the
    // document embeds and no place names.
    let data_parts = chart_data_parts(archive, charts, &embedded, notes);
    let named = embedded
        .iter()
        .filter(|part| named_objects.contains(part.as_str()))
        .count();
    unshown.add(
        UnshownKind::Object,
        embedded
            .len()
            .saturating_sub(data_parts)
            .saturating_sub(named),
    );
    unshown
}

/// The relationships the part at `name` declares, and whether it states them all. A part the package
/// does not carry, and an entry it left empty, both declare no relationship at all — nothing is lost,
/// and the caller keeps its conventional names silently. A part that is no relationship list, or an
/// entry that cannot be read back, declares nothing either but is not one the package lacks: its
/// caller names the conventional parts it falls back to. A part cut short declares the entries it
/// reached, and the `cut` it answers with is the loss its caller names beside them. A part whose walk
/// stopped on a fault answers the fault, which every caller that has a report to put it in names
/// with its part rather than reducing to a generic note.
fn read_relationships<A: PartSource>(
    archive: &mut A,
    name: &str,
) -> Result<Declared, crate::names::Fault> {
    match archive.read(name) {
        Entry::Bytes(xml) if blank(&xml) => Ok(Declared {
            entries: Some(Vec::new()),
            cut: false,
            lost_chunk: false,
        }),
        Entry::Bytes(xml) => crate::package::rels::parse(&xml),
        Entry::Missing => Ok(Declared {
            entries: Some(Vec::new()),
            cut: false,
            lost_chunk: false,
        }),
        Entry::Unreadable => Ok(Declared {
            entries: None,
            cut: false,
            lost_chunk: false,
        }),
    }
}

/// Whether a part's bytes carry nothing but whitespace (a byte-order mark included): an
/// entry the package left empty, which declares nothing rather than holding something unread.
fn blank(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes.iter().all(u8::is_ascii_whitespace)
}

/// What a part's own walk says about the part: whether it found an element of the kind the reader
/// reads the part for, and what its bytes say about an entry the package left empty. Whether the
/// part stopped short is the walk's own scope stack's answer ([`Scopes::still_open`]), so the part
/// keeps no second count of it.
struct Part<'a> {
    /// The part's bytes: what tells an entry the package left empty from one whose bytes
    /// are no document.
    bytes: &'a [u8],
    /// Whether the walk found an element of the kind the reader reads the part for.
    kind: bool,
}

impl<'a> Part<'a> {
    /// A part's walk over its own bytes.
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, kind: false }
    }

    /// Note that the walk found an element of the kind the reader reads the part for,
    /// wherever it stands: what tells a part holding what this reader came for from one
    /// holding something else.
    fn kind_seen(&mut self) {
        self.kind = true;
    }

    /// Whether the walk found an element of the kind the reader reads the part for, or the package
    /// left the entry empty: a part that is the one it is read as, whatever it states after that.
    fn is_the_part(&self) -> bool {
        self.kind || blank(self.bytes)
    }
}

/// The reason a reading gives a recognized OOXML package it cannot open — the container
/// unreadable, or a needed part missing or unparsable. A caller's refusal quotes it verbatim, so a
/// reading and a refusal cannot name the same failure differently.
pub(crate) fn corrupt_reason(family: Family) -> String {
    note(
        "reason_corrupt_or_unsupported",
        &[("extension", family.as_str())],
    )
}

/// The shared `recognized OOXML package of this kind that cannot be read` outcome.
fn unreadable(family: Family) -> DocOutcome {
    DocOutcome::Unreadable {
        reason: corrupt_reason(family),
    }
}

/// The unreadable outcome naming an archive bound the package reached.
pub(crate) fn bound_unreadable(family: Family, error: &crate::package::PackageError) -> DocOutcome {
    DocOutcome::Unreadable {
        reason: error.bound_note().unwrap_or_else(|| corrupt_reason(family)),
    }
}
/// Remove the pictures a refused reading wrote, and the output directory it created, so a reading
/// that answers unreadable leaves no artifact behind.
pub(crate) fn discard_artifacts(outcome: &DocOutcome, out_dir: &Path, out_dir_existed: bool) {
    if let DocOutcome::Text { images, .. } = outcome {
        for path in images {
            if let Err(error) = std::fs::remove_file(path) {
                tracing::warn!(path = %path.display(), error = %error, "document: failed to remove a picture of a refused reading");
            }
        }
    }
    if !out_dir_existed
        && let Err(error) = std::fs::remove_dir(out_dir)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %out_dir.display(), error = %error, "document: failed to remove the output directory of a refused reading");
    }
}

pub(crate) use crate::support::part_malformed_note;

/// The outcome for a part that is not readable XML, named with the part and the fault the reader
/// found: a caller can tell a file to fix from a document the engine does not support.
fn malformed(part: &str, reason: &str) -> DocOutcome {
    DocOutcome::Unreadable {
        reason: part_malformed_note(part, reason),
    }
}

#[cfg(test)]
pub(crate) mod test_fixtures {
    use std::io::Write;

    pub(crate) const DOCX_BODY: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>First paragraph</w:t></w:r></w:p><w:p><w:r><w:t>Second paragraph</w:t></w:r></w:p></w:body></w:document>"#;

    pub(crate) const COLUMN_CHART: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strCache><c:pt idx="0"><c:v>Jan</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:cat><c:val><c:numCache><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>20</c:v></c:pt></c:numCache></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#;

    /// Build a ZIP archive in memory from `(entry path, contents)` pairs.
    pub(crate) fn zip_fixture(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (path, contents) in entries {
            writer.start_file(*path, options).expect("start zip entry");
            writer.write_all(contents).expect("write zip entry");
        }
        writer.finish().expect("finish zip").into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::test_fixtures::*;
    use super::*;
    use crate::reading::{Reading, read};
    use crate::test_support::documents::PPTX_UNLISTED_MASTER;
    use crate::testing::{fixture, scratch};
    use std::fmt::Write as _;

    #[test]
    fn a_refused_reading_removes_the_pictures_it_wrote() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("pic.png");
        std::fs::write(&path, b"png").expect("a picture");
        let outcome = DocOutcome::text(
            String::new(),
            vec![path.clone()],
            Vec::new(),
            Unshown::default(),
        );
        discard_artifacts(&outcome, dir.path(), true);
        assert!(!path.exists(), "a refused reading leaves no artifact");
        assert!(dir.path().exists(), "an existing output directory stays");
        let created = dir.path().join("created");
        std::fs::create_dir(&created).expect("the output directory");
        let path = created.join("pic.png");
        std::fs::write(&path, b"png").expect("a picture");
        let outcome = DocOutcome::text(
            String::new(),
            vec![path.clone()],
            Vec::new(),
            Unshown::default(),
        );
        discard_artifacts(&outcome, &created, false);
        assert!(
            !created.exists(),
            "an output directory the reading created is removed"
        );
    }
    #[test]
    fn a_field_mark_value_folds_whitespace_and_drops_a_closing_bracket() {
        assert_eq!(field_mark_value("a]\n  b", 80), "a b");
        assert_eq!(field_mark_value("a]b", 80), "ab");
        assert_eq!(field_mark_value("a\u{1}b", 80), "a b");
        assert_eq!(field_mark_value("abc", 2), "ab");
    }
    #[test]
    fn a_relationship_list_cut_before_its_own_element_names_the_cut() {
        // The walk stopped inside the root's start tag, so the part declares no entry — and the cut
        // is still the part's loss, which its reader names, not a list that declares nothing.
        let declared = crate::package::rels::parse(
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships""#,
        )
        .expect("a cut is not a fault");
        assert!(declared.cut, "the cut is stated");
        assert!(declared.entries.is_none(), "it declares no entry");
    }

    #[test]
    fn a_cut_or_malformed_description_is_named_and_its_entries_are_delivered() {
        let cut = br#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Reached</dc:title><dc:subject"#.as_slice();
        let malformed = br#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Reached</dc:title></cp:wrong>"#.as_slice();
        let malformed_line = crate::support::scan_part("docProps/core.xml", malformed)
            .expect("a mismatched end tag is named");
        for (core, line) in [
            (cut, crate::support::part_cut_note("docProps/core.xml")),
            (malformed, malformed_line),
        ] {
            let bytes = zip_fixture(&[
                ("word/document.xml", DOCX_BODY),
                ("docProps/core.xml", core),
            ]);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } = convert_docx(&bytes, dir.path()) else {
                panic!("the package reads");
            };
            assert!(text.contains("title: Reached"), "{text}");
            assert_eq!(notes, [line]);
        }
    }

    #[test]
    fn pptx_reads_slides_with_notes_and_media() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/><p:sldId id="258" r:id="rId3"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide2.xml"/><Relationship Id="rId2" Target="slides/slide1.xml"/><Relationship Id="rId3" Target="slides/slide3.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Second slide text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>First slide </a:t></a:r><a:br/><a:r><a:t>continued</a:t></a:r></a:p><a:p><a:fld id="1" type="slidenum"><a:t>7</a:t></a:fld></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
            (
                "ppt/slides/slide3.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:fld id="2" type="datetime"><a:t>2026-01-01</a:t></a:fld></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
            // The notes relationship is not the first one, so resolving by position would pick the
            // image.
            (
                "ppt/slides/_rels/slide2.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/notesSlides/notesSlide1.xml",
                br#"<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Notes for the second slide</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#,
            ),
            ("ppt/media/pic.png", b"\x89PNG\r\n\x1a\nfake image bytes"),
            ("ppt/charts/chart1.xml", b"<chart/>"),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text {
            text,
            images,
            notes,
            unshown,
            ..
        } = convert_pptx(&bytes, dir.path())
        else {
            panic!("expected Text outcome for a well-formed pptx");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Second slide text\n\nSlide 1 notes:\n  Notes for the second slide\n\nSlide 2:\n  First slide\n  continued\n  [field slidenum]7\n\nSlide 3:\n  [field datetime]2026-01-01\n\nPictures:\n  pic.png: no place"
        );
        assert_eq!(images, vec![dir.path().join("pic.png")]);
        assert_eq!(unshown.lines(), ["1 chart(s) not shown"]);
        assert!(notes.is_empty(), "the fields are delivered: {notes:?}");
    }

    #[test]
    fn a_notes_table_is_numbered_in_its_own_block_and_keeps_its_lost_columns_note() {
        let columns = crate::vocabulary::vocabulary()
            .engine
            .pptx_table_columns_max
            + 1;
        let cells = concat!(
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>X</a:t></a:r></a:p>"#,
            "</a:txBody></a:tc>",
        )
        .repeat(columns);
        let grid = "<a:gridCol/>".repeat(columns);
        let table = format!(
            concat!(
                r#"<p:graphicFrame><a:graphic><a:graphicData>"#,
                r#"<a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
                "<a:tblGrid>{grid}</a:tblGrid><a:tr>{cells}</a:tr></a:tbl>",
                "</a:graphicData></a:graphic></p:graphicFrame>",
            ),
            grid = grid,
            cells = cells,
        );
        let slide = format!(
            concat!(
                r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
                r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
                r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                "<p:cSld><p:spTree>{table}</p:spTree></p:cSld></p:sld>",
            ),
            table = table,
        );
        let notes_xml = format!(
            concat!(
                r#"<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
                r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
                r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                "<p:cSld><p:spTree>{table}</p:spTree></p:cSld></p:notes>",
            ),
            table = table,
        );
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#,
            ),
            ("ppt/slides/slide1.xml", slide.as_bytes()),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/></Relationships>"#,
            ),
            ("ppt/notesSlides/notesSlide1.xml", notes_xml.as_bytes()),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert!(
            text.contains("Slide 1:\n  Table 1:"),
            "the slide's table is table 1: {text}"
        );
        assert!(
            text.contains("Slide 1 notes:\n  Table 1:"),
            "the notes' table is numbered in its own block: {text}"
        );
        assert!(
            notes.iter().any(|line| {
                line == "slide 1: 1 column left out of table 1: the table states more columns than this reader reads"
            }),
            "the slide's lost columns are named: {notes:?}"
        );
        assert!(
            notes.iter().any(|line| {
                line == "ppt/notesSlides/notesSlide1.xml: 1 column left out of table 1: the table states more columns than this reader reads"
            }),
            "the notes' lost columns are kept: {notes:?}"
        );
    }

    #[test]
    fn pptx_reports_a_deck_s_media_by_kind() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Only slide</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
            ("ppt/media/video1.mp4", b"video bytes"),
            ("ppt/media/sound.m4a", b"audio bytes"),
            ("ppt/media/image1.emf", b"EMF bytes this stack cannot decode"),
            ("ppt/media/scan.tiff", b"TIFF bytes this stack does not convert"),
            ("ppt/media/pic.png", b"\x89PNG\r\n\x1a\nfake image bytes"),
            ("ppt/embeddings/oleObject1.bin", b"OLE bytes"),
            ("ppt/charts/chart1.xml", b"<chart/>"),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text {
            images,
            notes,
            unshown,
            ..
        } = convert_pptx(&bytes, dir.path())
        else {
            panic!("expected Text outcome for a well-formed pptx");
        };
        assert_eq!(
            unshown.lines(),
            [
                "1 chart(s) not shown",
                "1 embedded object part(s) not shown",
                "1 embedded drawing(s) not shown",
                "1 embedded video(s) not shown",
                "1 embedded audio(s) not shown",
            ]
        );
        assert_eq!(
            notes,
            ["skipped 1 embedded image(s) in a format this pipeline cannot convert"]
        );
        assert_eq!(images, vec![dir.path().join("pic.png")]);
    }

    /// Read the package's media parts through [`deliver_pictures`] and return what it delivered,
    /// reported and left unshown.
    fn media_outcome(
        entries: &[(&str, &[u8])],
    ) -> (tempfile::TempDir, Vec<PathBuf>, Vec<String>, Unshown) {
        let bytes = zip_fixture(entries);
        let mut archive = Package::open(&bytes).expect("the package opens");
        let dir = tempfile::tempdir().expect("tempdir");
        let mut skipped = SkippedImages::default();
        let mut unshown = Unshown::default();
        let mut notes = Vec::new();
        let vector = VectorTexts::load(&mut archive, "ppt/media/");
        let (images, _) = deliver_pictures(
            &mut archive,
            &vector,
            &[],
            dir.path(),
            &mut skipped,
            &mut unshown,
            &mut notes,
        );
        notes.extend(skipped.notes());
        (dir, images, notes, unshown)
    }

    #[test]
    fn media_parts_are_delivered_by_bytes_not_by_name() {
        use crate::test_support::build::{bmp, gif, ico, tiff};
        let bmp = bmp();
        let mut large = bmp[14..].to_vec();
        large[4..8].copy_from_slice(&32_i32.to_le_bytes());
        large[8..12].copy_from_slice(&32_i32.to_le_bytes());
        large.resize(40 + 32 * 3 * 32, 0);
        let entries_owned = [
            ("ppt/media/photo.gif", gif()),
            ("ppt/media/bitmap.bmp", bmp.clone()),
            ("ppt/media/scan.tiff", tiff()),
            ("ppt/media/icon.ico", ico()),
            ("ppt/media/bare.dib", bmp[14..].to_vec()),
            ("ppt/media/large.dib", large),
        ];
        let entries: Vec<(&str, &[u8])> = entries_owned
            .iter()
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let (_dir, images, notes, unshown) = media_outcome(&entries);
        let mut names: Vec<String> = images
            .iter()
            .map(|path| {
                path.file_name()
                    .expect("a file name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "bare.png",
                "bitmap.png",
                "icon.png",
                "large.png",
                "photo.png",
                "scan.png"
            ]
        );
        for path in &images {
            let bytes = std::fs::read(path).expect("read the written picture");
            assert_eq!(
                crate::picture::sniff(&bytes),
                crate::picture::Format::Png,
                "{} is delivered as PNG",
                path.display()
            );
            image::open(path).expect("the written picture decodes");
        }
        assert!(notes.is_empty(), "{notes:?}");
        assert!(unshown.lines().is_empty(), "{:?}", unshown.lines());
    }

    #[test]
    fn an_extensionless_vector_media_part_is_counted_unshown() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><text>Drawing</text></svg>"#;
        let (_dir, images, notes, unshown) = media_outcome(&[("ppt/media/vector", svg)]);
        assert!(images.is_empty(), "{images:?}");
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(unshown.lines(), ["1 embedded drawing(s) not shown"]);
    }

    #[test]
    fn a_part_named_png_whose_bytes_are_gif_is_delivered_decoded() {
        use crate::test_support::build::gif;
        let gif = gif();
        let (_dir, images, notes, unshown) = media_outcome(&[("ppt/media/misnamed.png", &gif)]);
        assert_eq!(images.len(), 1, "{images:?}");
        let bytes = std::fs::read(&images[0]).expect("read the written picture");
        assert_eq!(crate::picture::sniff(&bytes), crate::picture::Format::Png);
        assert_ne!(
            bytes, gif,
            "the GIF bytes are decoded rather than delivered"
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert!(unshown.lines().is_empty(), "{:?}", unshown.lines());
    }

    #[test]
    fn multi_image_media_names_the_frame_count() {
        use crate::test_support::build::{animated_gif, animated_webp, multi_page_tiff};
        let gif = animated_gif();
        let tiff = multi_page_tiff();
        let webp = animated_webp();
        let (_dir, images, mut notes, _) = media_outcome(&[
            ("ppt/media/anim.gif", &gif),
            ("ppt/media/pages.tiff", &tiff),
            ("ppt/media/frames.webp", &webp),
        ]);
        assert_eq!(images.len(), 3, "{images:?}");
        let marks = &crate::vocabulary::vocabulary().marks;
        let mut expected: Vec<String> = [("anim.png", 2), ("pages.png", 2), ("frames.webp", 2)]
            .into_iter()
            .map(|(name, count)| {
                marks.format(
                    "note_picture_frames",
                    &[("name", name), ("count", &count.to_string())],
                )
            })
            .collect();
        notes.sort();
        expected.sort();
        assert_eq!(notes, expected);
    }

    #[test]
    fn heic_media_is_skipped_not_delivered() {
        use crate::test_support::build::heic;
        let heic = heic();
        let (_dir, images, notes, unshown) = media_outcome(&[
            ("ppt/media/phone.heic", &heic),
            ("ppt/media/photo.png", &heic),
        ]);
        assert!(images.is_empty(), "{images:?}");
        assert_eq!(
            notes,
            ["skipped 2 embedded image(s) in a format this pipeline cannot convert"]
        );
        assert!(unshown.lines().is_empty(), "{:?}", unshown.lines());
    }

    #[test]
    fn svg_and_emf_media_are_named_as_drawings() {
        use crate::test_support::build::{emf_with_bitmap, svg};
        let svg = svg();
        let emf = emf_with_bitmap();
        let (_dir, images, notes, unshown) = media_outcome(&[
            ("ppt/media/vector.svg", &svg),
            ("ppt/media/diagram.emf", &emf),
        ]);
        assert!(images.is_empty(), "{images:?}");
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(unshown.lines(), ["2 embedded drawing(s) not shown"]);
    }

    #[test]
    fn verbatim_pictures_keep_their_bytes_and_matching_names() {
        use crate::test_support::build::{jpeg, webp_picture};
        let png = crate::support::test::noisy_png(2, 2);
        let jpeg = jpeg();
        let webp = webp_picture();
        let entries_owned = [
            ("ppt/media/pic.png", png.clone()),
            ("ppt/media/photo.jpg", jpeg.clone()),
            ("ppt/media/other.jpeg", jpeg.clone()),
            ("ppt/media/image.webp", webp.clone()),
            ("ppt/media/misnamed.gif", png.clone()),
            ("ppt/media/misnamed.png", jpeg.clone()),
        ];
        let entries: Vec<(&str, &[u8])> = entries_owned
            .iter()
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let (_dir, images, notes, unshown) = media_outcome(&entries);
        let written: std::collections::HashMap<String, Vec<u8>> = images
            .iter()
            .map(|path| {
                (
                    path.file_name()
                        .expect("a file name")
                        .to_string_lossy()
                        .into_owned(),
                    std::fs::read(path).expect("read the written picture"),
                )
            })
            .collect();
        assert_eq!(written.get("pic.png"), Some(&png));
        assert_eq!(written.get("photo.jpg"), Some(&jpeg));
        assert_eq!(written.get("other.jpeg"), Some(&jpeg));
        assert_eq!(written.get("image.webp"), Some(&webp));
        assert_eq!(written.get("misnamed.png"), Some(&png));
        assert_eq!(written.get("misnamed.jpg"), Some(&jpeg));
        assert_eq!(written.len(), 6);
        assert!(notes.is_empty(), "{notes:?}");
        assert!(unshown.lines().is_empty(), "{:?}", unshown.lines());
    }

    #[test]
    fn pptx_reads_a_slide_outside_the_conventional_slides_directory() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides2/slide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides2/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Out-of-tree text</a:t></a:r></a:p></p:txBody></p:sp><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId2"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides2/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/></Relationships>"#,
            ),
            (
                "ppt/notesSlides/notesSlide1.xml",
                br#"<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Notes for the out-of-tree slide</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#,
            ),
            (
                "ppt/diagrams/data1.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>North</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Out-of-tree text\n  (diagram text)\n    North\n\n\
             Slide 1 notes:\n  Notes for the out-of-tree slide"
        );
        assert!(notes.is_empty(), "no part may be reported lost: {notes:?}");
    }

    /// A hidden slide is marked, keeps its number, and still says it is hidden when it holds
    /// nothing; `showMasterSp` is not the slide's own show flag.
    #[test]
    fn pptx_marks_a_hidden_slide_and_keeps_its_number() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/><p:sldId r:id="rId3"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/><Relationship Id="rId3" Target="slides/slide3.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld show="0" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Hidden</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld showMasterSp="0" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Shown</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/slide3.xml",
                br#"<p:sld show="0" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree/></p:sld>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1: (hidden slide)\n  Hidden\n\n\
             Slide 2:\n  (master shapes hidden)\n  Shown\n\n\
             Slide 3: (hidden slide) (no text)"
        );
    }

    #[test]
    fn pptx_reports_the_slide_parts_it_cannot_read() {
        let presentation: &'static [u8] = br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#;
        let presentation_rels: &'static [u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#;
        let slide: &'static [u8] = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Slide text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let notes_rels: &'static [u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/></Relationships>"#;
        let comments_rels: &'static [u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/></Relationships>"#;
        // One slide, with its own relationships part and whatever parts the case says the package
        // holds beside it.
        let deck = |rels: &'static [u8], extra: &[(&'static str, &'static [u8])]| {
            let mut entries: Vec<(&'static str, &'static [u8])> = vec![
                ("ppt/presentation.xml", presentation),
                ("ppt/_rels/presentation.xml.rels", presentation_rels),
                ("ppt/slides/slide1.xml", slide),
                ("ppt/slides/_rels/slide1.xml.rels", rels),
            ];
            entries.extend_from_slice(extra);
            entries
        };
        // A deck declaring three slides, the second of them never declared in
        // the presentation's relationships.
        let three_slides: &'static [u8] = br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/><p:sldId id="258" r:id="rId3"/></p:sldIdLst></p:presentation>"#;
        let three_slides_rels: &'static [u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId3" Target="slides/slide2.xml"/></Relationships>"#;
        let first_slide: &'static [u8] = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>First</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let third_slide: &'static [u8] = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Third</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let readable = "Slide 1:\n  Slide text";
        for (label, fixture, expected) in [
            (
                "a notes part the package does not hold",
                deck(notes_rels, &[]),
                (readable, ["slide 1 notes could not be read"].as_slice()),
            ),
            (
                "a relationships part cut mid-tag",
                deck(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId"#, &[]),
                (
                    readable,
                    [
                        "the part ppt/slides/_rels/slide1.xml.rels is cut short, so what it states \
                         after that point is not read",
                    ]
                    .as_slice(),
                ),
            ),
            (
                "a relationships part cut at an element boundary",
                deck(
                    br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>"#,
                    &[],
                ),
                // The entry before the cut is the slide's, so the notes part it names is looked for
                // and named as the part the package does not hold: the cut costs the list's tail, not
                // the whole list.
                (
                    readable,
                    [
                        "the part ppt/slides/_rels/slide1.xml.rels is cut short, so what it states \
                         after that point is not read",
                        "slide 1 notes could not be read",
                    ]
                    .as_slice(),
                ),
            ),
            (
                "a comments part the package does not hold",
                deck(comments_rels, &[]),
                (readable, ["slide 1 comments could not be read"].as_slice()),
            ),
            (
                "a comments part holding an error page",
                deck(
                    comments_rels,
                    &[("ppt/comments/comment1.xml", b"<html>404</html>")],
                ),
                (readable, ["slide 1 comments could not be read"].as_slice()),
            ),
            (
                "a slide whose own relationship never resolves",
                vec![
                    ("ppt/presentation.xml", three_slides),
                    ("ppt/_rels/presentation.xml.rels", three_slides_rels),
                    ("ppt/slides/slide1.xml", first_slide),
                    ("ppt/slides/slide2.xml", third_slide),
                ],
                (
                    "Slide 1:\n  First\n\nSlide 3:\n  Third",
                    ["slide 2 could not be read"].as_slice(),
                ),
            ),
        ] {
            let (expected_text, expected_notes) = expected;
            let bytes = zip_fixture(&fixture);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } = convert_pptx(&bytes, dir.path()) else {
                panic!("{label}: expected Text outcome for a readable presentation");
            };
            assert_eq!(text, expected_text, "{label}: the slides it could read");
            assert_eq!(
                notes, expected_notes,
                "{label}: the part it could not read is named once"
            );
        }
    }

    /// A notes part the slide declares is present but not readable XML: the notes are lost, and the
    /// note names the part and the fault rather than reporting it as a part the package does not hold.
    #[test]
    fn pptx_names_a_malformed_notes_part() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree/></p:cSld></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/></Relationships>"#,
            ),
            // `p:cSld` is closed by `p:notes`, so the part is not well-formed XML.
            (
                "ppt/notesSlides/notesSlide1.xml",
                br#"<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:cSld></p:notes></p:cSld>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { notes, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("a deck with one malformed notes part is still read");
        };
        assert!(
            notes
                .iter()
                .any(|note| note.contains("ppt/notesSlides/notesSlide1.xml")
                    && note.contains("not readable XML")),
            "no note names the notes part and its fault: {notes:?}"
        );
    }

    #[test]
    fn pptx_reads_comments_with_their_authors() {
        let legacy = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors" Target="commentAuthors.xml"/></Relationships>"#,
            ),
            (
                "ppt/commentAuthors.xml",
                br#"<p:cmAuthorLst><p:cmAuthor id="0" name="Anna Petrova" initials="AP"/><p:cmAuthor id="1" name="Ivan Petrov" initials="IP"/></p:cmAuthorLst>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Slide text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/></Relationships>"#,
            ),
            (
                "ppt/comments/comment1.xml",
                br#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cm authorId="0" idx="1" dt="2026-01-01T00:00:00"><p:pos x="1" y="2"/><p:text>needs a citation</p:text></p:cm><p:cm authorId="7" idx="2"><p:text>agreed</p:text></p:cm><p:cm authorId="1" idx="3"><p:text>  </p:text></p:cm><p:cm authorId="7" idx="4"><p:text/></p:cm></p:cmLst>"#,
            ),
        ]);
        let threaded = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2018/10/relationships/authors" Target="authors.xml"/></Relationships>"#,
            ),
            (
                "ppt/authors.xml",
                br#"<p188:authorLst><p188:author id="{5C4A1C0A-0000-0000-0000-000000000001}" name="Anna Petrova" initials="AP" userId="anna@example.com" providerId="AD"/><p188:author id="{5C4A1C0A-0000-0000-0000-000000000002}" name="Ivan Petrov" initials="IP" userId="ivan@example.com" providerId="AD"/></p188:authorLst>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Slide text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2018/10/relationships/comments" Target="../comments/modernComment_1.xml"/></Relationships>"#,
            ),
            (
                "ppt/comments/modernComment_1.xml",
                br#"<p188:cmLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p188:cm authorId="{5C4A1C0A-0000-0000-0000-000000000001}" idx="1"><p188:txBody><a:p><a:r><a:t>Needs</a:t></a:r><a:br/><a:r><a:t>a citation</a:t></a:r><a:fld id="1" type="slidenum"><a:t>7</a:t></a:fld></a:p><a:p><a:r><a:t>for the figure</a:t></a:r></a:p></p188:txBody><p188:replyLst><p188:reply authorId="{5C4A1C0A-0000-0000-0000-000000000002}"><p188:txBody><a:p><a:r><a:t>Agreed</a:t></a:r></a:p></p188:txBody></p188:reply></p188:replyLst></p188:cm></p188:cmLst>"#,
            ),
        ]);
        for (label, fixture, expected) in [
            (
                "legacy comments",
                legacy,
                "Slide 1:\n  Slide text\n\n\
                 Slide 1 comments:\n  Anna Petrova: needs a citation\n  agreed\n  \
                 Ivan Petrov: (no text)\n  (no text)",
            ),
            (
                "2018 threaded comments",
                threaded,
                "Slide 1:\n  Slide text\n\n\
                 Slide 1 comments:\n  Anna Petrova: Needs a citation[field slidenum]7 for the figure\n  \
                 Ivan Petrov: Agreed (reply to comment 1)",
            ),
        ] {
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, notes, .. } = convert_pptx(&fixture, dir.path()) else {
                panic!("{label}: expected Text outcome for a readable presentation");
            };
            assert_eq!(
                text, expected,
                "{label}: the comments printed under the slide"
            );
            assert!(
                notes.is_empty(),
                "{label}: the comments are shown: {notes:?}"
            );
        }
    }

    /// A modern comment's reply follows its comment and names the parent's 1-based order among
    /// the slide's comments, with legacy entries counted first.
    #[test]
    fn pptx_delivers_comment_replies_with_their_parents_order() {
        let fixture = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors" Target="commentAuthors.xml"/><Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2018/10/relationships/authors" Target="authors.xml"/></Relationships>"#,
            ),
            (
                "ppt/commentAuthors.xml",
                br#"<p:cmAuthorLst><p:cmAuthor id="0" name="Anna Petrova" initials="AP"/><p:cmAuthor id="1" name="Ivan Petrov" initials="IP"/></p:cmAuthorLst>"#,
            ),
            (
                "ppt/authors.xml",
                br#"<p188:authorLst><p188:author id="{5C4A1C0A-0000-0000-0000-000000000001}" name="Anna Petrova" initials="AP" userId="anna@example.com" providerId="AD"/><p188:author id="{5C4A1C0A-0000-0000-0000-000000000002}" name="Ivan Petrov" initials="IP" userId="ivan@example.com" providerId="AD"/></p188:authorLst>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Slide text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2018/10/relationships/comments" Target="../comments/modernComment_1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/></Relationships>"#,
            ),
            (
                "ppt/comments/comment1.xml",
                br#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cm authorId="0" idx="1"><p:text>legacy note</p:text></p:cm></p:cmLst>"#,
            ),
            (
                "ppt/comments/modernComment_1.xml",
                br#"<p188:cmLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p188:cm authorId="{5C4A1C0A-0000-0000-0000-000000000001}" idx="1"><p188:txBody><a:p><a:r><a:t>Modern note</a:t></a:r></a:p></p188:txBody><p188:replyLst><p188:reply authorId="{5C4A1C0A-0000-0000-0000-000000000002}"><p188:txBody><a:p><a:r><a:t>Agreed</a:t></a:r></a:p></p188:txBody></p188:reply><p188:reply authorId="{5C4A1C0A-0000-0000-0000-000000000001}"><p188:txBody><a:p><a:r><a:t>Also agreed</a:t></a:r></a:p></p188:txBody><p188:replyLst><p188:reply authorId="{5C4A1C0A-0000-0000-0000-000000000002}"><p188:txBody><a:p><a:r><a:t>Nested reply</a:t></a:r></a:p></p188:txBody></p188:reply></p188:replyLst></p188:reply></p188:replyLst></p188:cm></p188:cmLst>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, notes, .. } = convert_pptx(&fixture, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Slide text\n\n\
             Slide 1 comments:\n  Anna Petrova: legacy note\n  Anna Petrova: Modern note\n  \
             Ivan Petrov: Agreed (reply to comment 2)\n  \
             Anna Petrova: Also agreed (reply to comment 2)\n  \
             Ivan Petrov: Nested reply (reply to comment 4)"
        );
        assert!(notes.is_empty(), "the comments are shown: {notes:?}");
    }

    fn own_title_placeholders() -> Vec<u8> {
        zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/><p:sldId r:id="rId3"/><p:sldId r:id="rId4"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/><Relationship Id="rId3" Target="slides/slide3.xml"/><Relationship Id="rId4" Target="slides/slide4.xml"/></Relationships>"#,
            ),
            // An own `type="title"` marks the placeholder; a shape with no
            // `<p:ph>` (a heading written as a plain text box) is ordinary text.
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Quarterly review</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:txBody><a:p><a:r><a:t>Heading as a text box</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // `ctrTitle` is a title too.
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Centred title</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // An empty title placeholder adds no mark; the body still reads.
            (
                "ppt/slides/slide3.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p/></p:txBody></p:sp><p:sp><p:txBody><a:p><a:r><a:t>Only body</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // A slide that holds only its title must not read `(no text)`.
            (
                "ppt/slides/slide4.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Title only</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
        ])
    }

    /// A deck whose five slides inherit their titles from the layout parts their
    /// own relationships name.
    fn layout_inherited_titles() -> Vec<u8> {
        zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/><p:sldId r:id="rId3"/><p:sldId r:id="rId4"/><p:sldId r:id="rId5"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/><Relationship Id="rId3" Target="slides/slide3.xml"/><Relationship Id="rId4" Target="slides/slide4.xml"/><Relationship Id="rId5" Target="slides/slide5.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph idx="10"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Inherited title</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="11"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Body</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // The same `idx` under a layout that declares its title elsewhere.
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph idx="10"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Not a title here</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // A second slide of the layout the first one uses.
            (
                "ppt/slides/slide3.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph idx="10"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Shared layout title</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // A placeholder naming neither type nor `idx`: the schema defaults
            // it to the layout's `idx` 0, which that layout declares a title.
            (
                "ppt/slides/slide4.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Defaulted title</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            // ...but the same layout's `idx` 1 is its body, whatever the type
            // defaults to.
            (
                "ppt/slides/slide5.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="obj" idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Defaulted body</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout2.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/_rels/slide3.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/_rels/slide4.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout3.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/_rels/slide5.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout3.xml"/></Relationships>"#,
            ),
            (
                "ppt/slideLayouts/slideLayout1.xml",
                br#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title" idx="10"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>LAYOUT TITLE</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="body" idx="11"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>LAYOUT BODY</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sldLayout>"#,
            ),
            (
                "ppt/slideLayouts/slideLayout2.xml",
                br#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title" idx="20"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>OTHER LAYOUT TITLE</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sldLayout>"#,
            ),
            // Its title carries no `idx`, which the schema defaults to 0.
            (
                "ppt/slideLayouts/slideLayout3.xml",
                br#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>DEFAULTED LAYOUT TITLE</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>LAYOUT BODY</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sldLayout>"#,
            ),
        ])
    }

    #[test]
    fn pptx_marks_a_title_from_the_slide_or_its_layout() {
        for (label, fixture, expected) in [
            (
                "titles the slide itself declares",
                own_title_placeholders(),
                "Slide 1:\n  (title) Quarterly review\n  Heading as a text box\n\n\
                 Slide 2:\n  (title) Centred title\n\n\
                 Slide 3:\n  Only body\n\n\
                 Slide 4:\n  (title) Title only",
            ),
            (
                "titles inherited from the slide's layout",
                layout_inherited_titles(),
                "Layouts:\n  1. (no name)\n  2. (no name)\n  3. (no name)\n\n\
                 Slide 1:\n  (layout 1) (no name)\n  (title) Inherited title\n  Body\n\n\
                 Slide 2:\n  (layout 2) (no name)\n  Not a title here\n\n\
                 Slide 3:\n  (layout 1) (no name)\n  (title) Shared layout title\n\n\
                 Slide 4:\n  (layout 3) (no name)\n  (title) Defaulted title\n\n\
                 Slide 5:\n  (layout 3) (no name)\n  Defaulted body",
            ),
        ] {
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, .. } = convert_pptx(&fixture, dir.path()) else {
                panic!("{label}: expected Text outcome for a readable presentation");
            };
            assert_eq!(text, expected, "{label}: the title marks printed");
        }
    }

    #[test]
    fn pptx_lists_the_deck_s_layouts_and_each_slide_names_its_own() {
        let first = title_shape("First slide");
        let second = body_shape("Second slide");
        let bytes = deck_with_layouts(
            &[Some("Title and Content"), Some("Title Only")],
            &[(Some(0), first.as_str()), (Some(1), second.as_str())],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Layouts:\n  1. Title and Content\n  2. Title Only\n\n\
             Slide 1:\n  (layout 1) Title and Content\n  (title) First slide\n\n\
             Slide 2:\n  (layout 2) Title Only\n  Second slide"
        );
    }

    #[test]
    fn pptx_prints_an_unnamed_layout_as_no_name() {
        let bytes = deck_with_layouts(&[None], &[(Some(0), "")]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Layouts:\n  1. (no name)\n\nSlide 1:\n  (layout 1) (no name)\n  (no text)"
        );
    }

    #[test]
    fn pptx_prints_no_layout_line_for_a_slide_without_one() {
        let first = title_shape("With layout");
        let second = body_shape("Without layout");
        let bytes = deck_with_layouts(
            &[Some("Title Only")],
            &[(Some(0), first.as_str()), (None, second.as_str())],
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Layouts:\n  1. Title Only\n\n\
             Slide 1:\n  (layout 1) Title Only\n  (title) With layout\n\n\
             Slide 2:\n  Without layout"
        );
    }

    #[test]
    fn pptx_lists_the_layouts_of_a_deck_that_names_no_master() {
        // `p:sldMasterIdLst` is optional: the presentation names no master, yet the package holds
        // the master and its five layout parts, which are listed in part-number order.
        let directory = scratch();
        let input = fixture(
            directory.path(),
            PPTX_UNLISTED_MASTER.name,
            (PPTX_UNLISTED_MASTER.build)(),
        );
        let Reading::Text { text, .. } = read(&input, PPTX_UNLISTED_MASTER.name, directory.path())
        else {
            panic!("the deck reads");
        };
        assert!(
            text.contains(
                "Layouts:\n  1. Title and Content\n  2. Title Only\n  3. Two Content\n  \
                 4. (no name)\n  5. Unframed Title"
            ),
            "the deck's layouts are not listed:\n{text}"
        );
        assert!(
            text.contains("Slide 1:\n  (layout 1) Title and Content"),
            "the slide does not name its own layout:\n{text}"
        );
    }

    #[test]
    fn pptx_prints_a_table_block_where_the_table_sits() {
        let shapes = format!(
            "{}{}{}",
            body_shape("Before"),
            table_2x2([["A1", "B1"], ["A2", "B2"]]),
            body_shape("After")
        );
        let bytes = deck_with_layouts(&[], &[(None, shapes.as_str())]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Before\n  Table 1: 2 rows, 2 columns\n    R1: C1: A1 | C2: B1\n    R2: C1: A2 | C2: B2\n  After"
        );
    }

    #[test]
    fn pptx_names_a_present_but_unreadable_layout_part() {
        for layout in [b"not xml at all".as_slice(), b"<foo/>".as_slice()] {
            let bytes = deck_with_unreadable_layout(layout);
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { notes, .. } = convert_pptx(&bytes, dir.path()) else {
                panic!("expected Text outcome for a readable presentation");
            };
            let expected =
                crate::support::part_unreadable_note("ppt/slideLayouts/slideLayout1.xml");
            assert!(notes.contains(&expected), "notes: {notes:?}");
        }
    }

    #[test]
    fn pptx_does_not_read_an_embedded_objects_preview_text() {
        let shapes = concat!(
            r"<p:sp><p:txBody><a:p><a:r><a:t>Shown</a:t></a:r></a:p></p:txBody></p:sp>",
            r"<p:sp><p:oleObj><p:txBody><a:p><a:r><a:t>Preview</a:t></a:r></a:p></p:txBody></p:oleObj></p:sp>",
        );
        let bytes = deck_with_layouts(&[], &[(None, shapes)]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(text, "Slide 1:\n  Shown\n  Embedded object (embedded part)");
    }

    #[test]
    fn pptx_names_a_self_closing_embedded_object() {
        let shapes = r#"<p:sp><p:oleObj progId="Excel.Sheet.12"/></p:sp>"#;
        let bytes = deck_with_layouts(&[], &[(None, shapes)]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(text, "Slide 1:\n  Embedded object (Excel.Sheet.12)");
    }

    #[test]
    fn a_generic_embedded_part_extension_is_not_printed_as_its_kind() {
        let content_types = crate::package::content_types::ContentTypes {
            overrides: Vec::new(),
            defaults: vec![(
                "bin".to_owned(),
                "application/vnd.openxmlformats-officedocument.oleobject".to_owned(),
            )],
        };
        assert_eq!(
            object_kind(
                None,
                false,
                false,
                Some("word/embeddings/oleObject2.bin"),
                &content_types,
            ),
            mark("object_kind_embedded")
        );
    }

    #[test]
    fn an_embedded_object_kind_stays_on_one_line() {
        let empty = crate::package::content_types::ContentTypes {
            overrides: Vec::new(),
            defaults: Vec::new(),
        };
        assert_eq!(
            object_kind(Some("Excel.Sheet.12\nInjected"), false, false, None, &empty),
            "Excel.Sheet.12\\nInjected"
        );
        let content_types = crate::package::content_types::ContentTypes {
            overrides: vec![(
                "word/embeddings/object1.xyz".to_owned(),
                "application/x-object\nInjected".to_owned(),
            )],
            defaults: Vec::new(),
        };
        assert_eq!(
            object_kind(
                None,
                false,
                false,
                Some("word/embeddings/object1.xyz"),
                &content_types,
            ),
            "application/x-object\\nInjected"
        );
        assert_eq!(
            object_kind(
                None,
                false,
                false,
                Some("word/embeddings/object.xyz\nInjected"),
                &empty,
            ),
            "xyz\\nInjected"
        );
    }

    #[test]
    fn pptx_prints_a_merged_cell_s_range_and_leaves_the_absorbed_cell_empty() {
        let table = concat!(
            r#"<p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:tblGrid><a:gridCol/><a:gridCol/></a:tblGrid>"#,
            r#"<a:tr><a:tc gridSpan="2"><a:txBody><a:bodyPr/>"#,
            r#"<a:p><a:r><a:t>Merged</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc hMerge="1"><a:txBody><a:bodyPr/><a:p/></a:txBody></a:tc></a:tr>"#,
            r#"<a:tr><a:tc><a:txBody><a:bodyPr/>"#,
            r#"<a:p><a:r><a:t>A2</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc><a:txBody><a:bodyPr/>"#,
            r#"<a:p><a:r><a:t>B2</a:t></a:r></a:p></a:txBody></a:tc></a:tr>"#,
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        );
        let bytes = deck_with_layouts(&[], &[(None, table)]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Table 1: 2 rows, 2 columns\n\
             \x20   R1: C1 (spans C1-C2): Merged | C2 (part of R1C1):\n\
             \x20   R2: C1: A2 | C2: B2"
        );
    }

    #[test]
    fn pptx_prints_a_slot_a_row_states_no_cell_for_as_an_empty_cell() {
        let table = concat!(
            r#"<p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:tblGrid><a:gridCol/><a:gridCol/><a:gridCol/></a:tblGrid>"#,
            r#"<a:tr><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>A1</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>B1</a:t></a:r></a:p></a:txBody></a:tc></a:tr>"#,
            r#"<a:tr><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>A2</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>B2</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>C2</a:t></a:r></a:p></a:txBody></a:tc></a:tr>"#,
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        );
        let bytes = deck_with_layouts(&[], &[(None, table)]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Table 1: 2 rows, 3 columns\n    R1: C1: A1 | C2: B1 | C3:\n    R2: C1: A2 | C2: B2 | C3: C2"
        );
    }

    #[test]
    fn pptx_joins_a_cell_s_paragraphs_on_its_one_line() {
        let table = concat!(
            r#"<p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:tblGrid><a:gridCol/></a:tblGrid>"#,
            r#"<a:tr><a:tc><a:txBody><a:bodyPr/>"#,
            r#"<a:p><a:r><a:t>one</a:t></a:r></a:p>"#,
            r#"<a:p><a:r><a:t>two</a:t></a:r></a:p>"#,
            r#"</a:txBody></a:tc></a:tr>"#,
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        );
        let bytes = deck_with_layouts(&[], &[(None, table)]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  Table 1: 1 row, 1 column\n    R1: C1: one two"
        );
    }

    #[test]
    fn pptx_table_spans_slice_each_cell_s_text_body() {
        let xml = concat!(
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:tblGrid><a:gridCol/><a:gridCol/></a:tblGrid>"#,
            r#"<a:tr><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>A1</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>B1</a:t></a:r></a:p></a:txBody></a:tc></a:tr>"#,
            r#"<a:tr><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>A2</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>B2</a:t></a:r></a:p></a:txBody></a:tc></a:tr>"#,
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:cSld></p:sld>",
        );
        let tables = pptx_table::tables(xml.as_bytes());
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (2, 2));
        assert_eq!(table.cells.len(), 4);
        for (index, text) in ["A1", "B1", "A2", "B2"].into_iter().enumerate() {
            let cell = &table.cells[index];
            assert_eq!((cell.row, cell.column), (index / 2, index % 2));
            assert_eq!(cell.owner, (index / 2, index % 2));
            assert_eq!(cell.columns, 1);
            assert_eq!(cell.lines, vec![text.to_owned()]);
            let span = cell.body.expect("a cell's text body");
            let body = &xml[span.start..span.end];
            assert!(
                body.contains(&format!("<a:t>{text}</a:t>")),
                "the span slices the cell's body: {body}"
            );
            assert!(
                xml[span.close_at..].starts_with("</a:txBody>"),
                "`close_at` is where the close tag begins"
            );
            assert!(span.start < span.close_at && span.close_at < span.end);
        }
    }

    /// A ZIP from entries built at run time, which [`deck_with_layouts`] needs.
    fn zip_owned(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
        let borrowed: Vec<(&str, &[u8])> = entries
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        zip_fixture(&borrowed)
    }

    /// A deck whose one master offers `layouts` in order and whose `slides` each name one of them
    /// (0-based; `None` for a slide with no layout relationship) and draw `shapes`.
    #[expect(
        clippy::too_many_lines,
        reason = "one deck's parts are built in one place, so a test states only what differs"
    )]
    fn deck_with_layouts(layouts: &[Option<&str>], slides: &[(Option<usize>, &str)]) -> Vec<u8> {
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        let mut presentation = String::from(
            r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        );
        if !layouts.is_empty() {
            presentation.push_str(
                r#"<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdMaster"/></p:sldMasterIdLst>"#,
            );
        }
        presentation.push_str("<p:sldIdLst>");
        for number in 1..=slides.len() {
            write!(
                presentation,
                r#"<p:sldId id="{}" r:id="rId{number}"/>"#,
                255 + number
            )
            .expect("a string writes");
        }
        presentation.push_str("</p:sldIdLst></p:presentation>");
        entries.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));

        let mut rels = String::from(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        );
        if !layouts.is_empty() {
            rels.push_str(
                r#"<Relationship Id="rIdMaster" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
            );
        }
        for number in 1..=slides.len() {
            write!(
                rels,
                r#"<Relationship Id="rId{number}" Target="slides/slide{number}.xml"/>"#
            )
            .expect("a string writes");
        }
        rels.push_str("</Relationships>");
        entries.push((
            "ppt/_rels/presentation.xml.rels".to_owned(),
            rels.into_bytes(),
        ));

        if !layouts.is_empty() {
            let mut master = String::from(
                "<p:sldMaster xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldLayoutIdLst>",
            );
            let mut master_rels = String::from(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            );
            for (index, _) in layouts.iter().enumerate() {
                let id = index + 1;
                write!(
                    master,
                    r#"<p:sldLayoutId id="{}" r:id="rId{id}"/>"#,
                    2_147_483_648 + id
                )
                .expect("a string writes");
                write!(
                    master_rels,
                    r#"<Relationship Id="rId{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout{id}.xml"/>"#
                )
                .expect("a string writes");
            }
            master.push_str("</p:sldLayoutIdLst></p:sldMaster>");
            master_rels.push_str("</Relationships>");
            entries.push((
                "ppt/slideMasters/slideMaster1.xml".to_owned(),
                master.into_bytes(),
            ));
            entries.push((
                "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_owned(),
                master_rels.into_bytes(),
            ));
            for (index, name) in layouts.iter().enumerate() {
                let id = index + 1;
                let c_sld = name.map_or_else(
                    || "<p:cSld><p:spTree/></p:cSld>".to_owned(),
                    |name| format!(r#"<p:cSld name="{name}"><p:spTree/></p:cSld>"#),
                );
                let layout = format!(
                    "<p:sldLayout xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{c_sld}</p:sldLayout>"
                );
                entries.push((
                    format!("ppt/slideLayouts/slideLayout{id}.xml"),
                    layout.into_bytes(),
                ));
            }
        }

        for (index, (layout, shapes)) in slides.iter().enumerate() {
            let number = index + 1;
            let slide = format!(
                r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"#
            );
            entries.push((format!("ppt/slides/slide{number}.xml"), slide.into_bytes()));
            if let Some(layout) = layout {
                let target = layout + 1;
                let rels = format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout{target}.xml"/></Relationships>"#
                );
                entries.push((
                    format!("ppt/slides/_rels/slide{number}.xml.rels"),
                    rels.into_bytes(),
                ));
            }
        }
        zip_owned(&entries)
    }

    /// A deck whose one master lists one layout part holding `layout` bytes and one empty slide.
    fn deck_with_unreadable_layout(layout: &[u8]) -> Vec<u8> {
        let entries: Vec<(String, Vec<u8>)> = vec![
            (
                "ppt/presentation.xml".to_owned(),
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdMaster"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#.to_vec(),
            ),
            (
                "ppt/_rels/presentation.xml.rels".to_owned(),
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#.to_vec(),
            ),
            (
                "ppt/slideMasters/slideMaster1.xml".to_owned(),
                br#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#.to_vec(),
            ),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_owned(),
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#.to_vec(),
            ),
            (
                "ppt/slideLayouts/slideLayout1.xml".to_owned(),
                layout.to_vec(),
            ),
            (
                "ppt/slides/slide1.xml".to_owned(),
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree/></p:cSld></p:sld>"#.to_vec(),
            ),
        ];
        zip_owned(&entries)
    }

    /// A shape holding one paragraph of body text.
    fn body_shape(text: &str) -> String {
        format!(r"<p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>")
    }

    /// A shape whose placeholder is the slide's title.
    fn title_shape(text: &str) -> String {
        format!(
            r#"<p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
        )
    }

    /// A graphic frame drawing a two-by-two table of `cells`.
    fn table_2x2(cells: [[&str; 2]; 2]) -> String {
        let mut rows = String::new();
        for row in cells {
            rows.push_str("<a:tr>");
            for cell in row {
                write!(
                    rows,
                    r"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>{cell}</a:t></a:r></a:p></a:txBody></a:tc>"
                )
                .expect("a string writes");
            }
            rows.push_str("</a:tr>");
        }
        format!(
            r#"<p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:tblGrid><a:gridCol/><a:gridCol/></a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
        )
    }

    #[test]
    fn pptx_reads_diagram_text_from_the_data_model() {
        let points = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/></Relationships>"#,
            ),
            (
                "ppt/diagrams/data1.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt type="node"><dgm:prSet phldrT="[Text]"/><dgm:t><a:p><a:r><a:t>North</a:t></a:r></a:p><a:p><a:fld id="1" type="slidenum"><a:t>7</a:t></a:fld></a:p></dgm:t></dgm:pt><dgm:pt type="node"><dgm:prSet phldr="1" phldrT="[Text]"/><dgm:t><a:p><a:r><a:t>Placeholder</a:t></a:r></a:p></dgm:t></dgm:pt><dgm:pt type="asst"><dgm:t><a:p><a:r><a:t>Assistant</a:t></a:r></a:p></dgm:t></dgm:pt><dgm:pt><dgm:t><a:p><a:r><a:t>South</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
            // A slide whose only diagram is read but shows no text still holds
            // its diagram: it must not read as a slide with no text at all.
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data2.xml"/></Relationships>"#,
            ),
            (
                "ppt/diagrams/data2.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt type="doc"><dgm:prSet phldr="1"/><dgm:t><a:p><a:r><a:t>Hint</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
        ]);
        let once_per_slide = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/></Relationships>"#,
            ),
            // `rId1` twice, in shapes either side of `rId2`: two sections, not
            // three, and in shape order.
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId2"/></a:graphicData></a:graphic></p:graphicFrame><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            // The same data part reads again on its own slide.
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data2.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/></Relationships>"#,
            ),
            (
                "ppt/diagrams/data1.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>North</a:t></a:r></a:p></dgm:t></dgm:pt><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>South</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
            (
                "ppt/diagrams/data2.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>Alpha</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
        ]);
        for (label, fixture, expected) in [
            (
                "points, their types and the placeholders among them",
                points,
                "Slide 1:\n  (diagram text)\n    North\n    [field slidenum]7\n    Assistant\n    South\n\n\
                 Slide 2:\n  (diagram text)",
            ),
            (
                "each diagram once per slide, in shape order",
                once_per_slide,
                "Slide 1:\n  (diagram text)\n    North\n    South\n  (diagram text)\n    Alpha\n\n\
                 Slide 2:\n  (diagram text)\n    North\n    South",
            ),
        ] {
            let dir = tempfile::tempdir().expect("tempdir");
            let DocOutcome::Text { text, .. } = convert_pptx(&fixture, dir.path()) else {
                panic!("{label}: expected Text outcome for a readable presentation");
            };
            assert_eq!(text, expected, "{label}: the diagram text printed");
        }
    }

    #[test]
    fn pptx_reports_a_diagram_whose_data_cannot_be_read() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/><p:sldId r:id="rId3"/><p:sldId r:id="rId4"/><p:sldId r:id="rId5"/><p:sldId r:id="rId6"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/><Relationship Id="rId3" Target="slides/slide3.xml"/><Relationship Id="rId4" Target="slides/slide4.xml"/><Relationship Id="rId5" Target="slides/slide5.xml"/><Relationship Id="rId6" Target="slides/slide6.xml"/></Relationships>"#,
            ),
            // The data part the relationship names is not in the package.
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/></Relationships>"#,
            ),
            // No relationship resolves the id at all.
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            // The data model is there but the package cut it short: the text
            // after the cut is not passed off as everything it held.
            (
                "ppt/slides/slide3.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide3.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data3.xml"/></Relationships>"#,
            ),
            (
                "ppt/diagrams/data3.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>Cut off</a:t>"#,
            ),
            // A part that parses as XML but is no diagram data model (an error
            // page a producer left in its place) is named as lost too.
            (
                "ppt/slides/slide4.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide4.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data4.xml"/></Relationships>"#,
            ),
            ("ppt/diagrams/data4.xml", br"<html>404 Not Found</html>"),
            // No diagram at all.
            (
                "ppt/slides/slide5.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Plain</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/slide6.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:lo="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { text, .. } = convert_pptx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a readable presentation");
        };
        assert_eq!(
            text,
            "Slide 1:\n  (diagram text could not be read)\n\n\
             Slide 2:\n  (diagram text could not be read)\n\n\
             Slide 3:\n  (diagram text could not be read)\n\n\
             Slide 4:\n  (diagram text could not be read)\n\n\
             Slide 5:\n  Plain\n\n\
             Slide 6:\n  (diagram text could not be read)"
        );
    }

    #[test]
    fn pptx_text_is_the_diagram_text_a_reading_showed_per_slide() {
        let bytes = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="rId1"/><p:sldId r:id="rId2"/><p:sldId r:id="rId3"/><p:sldId r:id="rId4"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/><Relationship Id="rId3" Target="slides/slide3.xml"/><Relationship Id="rId4" Target="slides/slide4.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId2"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data2.xml"/></Relationships>"#,
            ),
            // A placeholder point is skipped and a hint alone is not: the same
            // rule the reading marks its diagram text by.
            (
                "ppt/diagrams/data1.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt><dgm:t><a:p><a:r><a:t>North</a:t></a:r></a:p><a:p><a:r><a:t>Second line</a:t></a:r></a:p></dgm:t></dgm:pt><dgm:pt><dgm:prSet phldr="1"/><dgm:t><a:p><a:r><a:t>Placeholder</a:t></a:r></a:p></dgm:t></dgm:pt><dgm:pt><dgm:prSet phldrT="[Text]"/><dgm:t><a:p><a:r><a:t>Hinted</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
            (
                "ppt/diagrams/data2.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt><dgm:t><a:p><a:r><a:t>South</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
            // A diagram the package cut short: its text is lost, so the slide is
            // absent rather than holding text a refusal could quote.
            (
                "ppt/slides/slide2.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data3.xml"/></Relationships>"#,
            ),
            (
                "ppt/diagrams/data3.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt><dgm:t><a:p><a:r><a:t>Cut off</a:t>"#,
            ),
            // A slide with no diagram at all, and one whose diagram is only
            // placeholders, both contribute nothing.
            (
                "ppt/slides/slide3.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Plain</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/slide4.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:spTree><p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId1"/></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide4.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data4.xml"/></Relationships>"#,
            ),
            (
                "ppt/diagrams/data4.xml",
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt><dgm:prSet phldr="1"/><dgm:t><a:p><a:r><a:t>Placeholder</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
            ),
        ]);
        let text = pptx_text(&bytes).diagrams;
        assert_eq!(text.len(), 1, "only slide 1 shows text: {text:?}");
        assert_eq!(
            text.get("ppt/slides/slide1.xml"),
            Some(&vec![
                "North\nSecond line\nHinted".to_owned(),
                "South".to_owned()
            ]),
            "one entry per diagram that shows text, in shape order: {text:?}"
        );

        // A package that is not a presentation holds no diagram text, and one
        // whose bytes are not a package at all neither.
        assert!(pptx_text(b"not a package").diagrams.is_empty());
        assert!(
            pptx_text(&zip_fixture(&[("word/document.xml", DOCX_BODY)]))
                .diagrams
                .is_empty()
        );
    }

    /// A media entry name carrying a bracket would close the `[File ...]` note
    /// (and the `[IMAGE:...]` marker built from it) early.
    #[test]
    fn docx_media_entry_names_are_marker_safe() {
        let bytes = zip_fixture(&[
            ("word/document.xml", DOCX_BODY),
            ("word/media/a]b.png", b"\x89PNG\r\n\x1a\nfake image bytes"),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let DocOutcome::Text { images, .. } = convert_docx(&bytes, dir.path()) else {
            panic!("expected Text outcome for a well-formed docx");
        };
        assert_eq!(images, vec![dir.path().join("a_b.png")]);
    }

    /// The fallback of an alternate content block is the page's text only when the choice beside it
    /// prints nothing this reader renders.
    #[test]
    fn a_deck_reads_the_fallback_of_a_choice_it_cannot_render() {
        let unrendered = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><mc:AlternateContent><mc:Choice Requires="a14"><a14:ink/></mc:Choice><mc:Fallback><a:r><a:t>drawn by an older reader</a:t></a:r></mc:Fallback></mc:AlternateContent></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let text = slide_text(unrendered, |_, _| false, false, None).expect("a slide");
        assert!(
            text.lines.iter().any(|line| line.contains("older reader")),
            "the fallback is read: {:?}",
            text.lines
        );
        let rendered = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><mc:AlternateContent><mc:Choice Requires="a14"><a:r><a:t>newer markup</a:t></a:r></mc:Choice><mc:Fallback><a:r><a:t>older markup</a:t></a:r></mc:Fallback></mc:AlternateContent></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let text = slide_text(rendered, |_, _| false, false, None).expect("a slide");
        assert!(
            text.lines.iter().any(|line| line.contains("newer markup")),
            "the choice is read: {:?}",
            text.lines
        );
        assert!(
            !text.lines.iter().any(|line| line.contains("older markup")),
            "the fallback is not drawn beside it: {:?}",
            text.lines
        );
        // A fallback with no choice before it in its block is the only branch there is: a page that
        // draws it is a page the reading delivers, however abnormal the markup.
        let alone = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree><p:sp><p:txBody><a:p><mc:AlternateContent><mc:Fallback><a:r><a:t>no choice at all</a:t></a:r></mc:Fallback></mc:AlternateContent></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let text = slide_text(alone, |_, _| false, false, None).expect("a slide");
        assert!(
            text.lines.iter().any(|line| line.contains("no choice")),
            "a fallback standing alone is read: {:?}",
            text.lines
        );
    }
    #[test]
    fn a_rotation_only_decode_obeys_the_decode_cap() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut skipped = SkippedImages::default();
        let mut unshown = Unshown::default();
        let mut notes = Vec::new();
        let max = crate::vocabulary::vocabulary().reading.crop_decode_max;
        let mut sink = PictureSink {
            out_dir: dir.path(),
            skipped: &mut skipped,
            unshown: &mut unshown,
            notes: &mut notes,
            next_suffix: HashMap::new(),
            counted: HashSet::new(),
            crop_failed_noted: HashSet::new(),
            crop_decodes: max,
            crop_decode_max: max,
            delivered: HashMap::new(),
            failed: HashSet::new(),
            images: Vec::new(),
            statements: Vec::new(),
        };
        let mut placement = Placement::new("word/media/pic.png".to_owned(), Place::None);
        placement.transform.rotation_deg = 90.0;
        let content = crate::test_support::build::png();
        assert!(matches!(
            sink.prepare(&content, &placement),
            Prepared::Unchanged {
                failure: HeldFailure::Capped
            }
        ));
    }
}
