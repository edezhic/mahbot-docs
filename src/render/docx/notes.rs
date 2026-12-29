use super::word::WordPage;
use super::{
    BTreeSet, Block, Comments, Context, Counters, DOCX_BODY_PART, DOCX_ENDNOTES_PART,
    DOCX_FOOTNOTES_PART, Faces, Fields, Furniture, HashMap, Item, Layout, Node, Package, Page,
    PageMeta, PageSlice, Piece, RefCell, RevisionMark, RevisionState, Rule, Section, Settings,
    Styles, VecDeque, expand_comments, numbering, page, read_blocks, related_part, rgb, vocabulary,
};
use crate::numbering::note_id;
use crate::writing::page::FIT;

/// Whether a separator entry states anything beyond its separator rule: text, a picture or a
/// drawing the renderer does not draw.
pub(super) fn separator_is_custom(node: &Node) -> bool {
    if !node.text.trim().is_empty() {
        return true;
    }
    if matches!(
        node.name.as_str(),
        "w:t" | "w:drawing" | "w:pict" | "w:object" | "w:sym"
    ) {
        return true;
    }
    node.children.iter().any(separator_is_custom)
}

/// The footnotes and endnotes a package states, by id, each with whether the part carries a
/// separator and a continuation separator, and the comments their definitions anchor.
pub(super) fn read_notes(
    package: &Package<'_>,
    styles: &Styles,
    faces: &Faces,
    revisions: &RefCell<RevisionState>,
    comments: &Comments,
) -> NoteSet {
    let footnotes = related_part(package, DOCX_BODY_PART, "/footnotes", DOCX_FOOTNOTES_PART);
    let endnotes = related_part(package, DOCX_BODY_PART, "/endnotes", DOCX_ENDNOTES_PART);
    NoteSet {
        footnotes: read_note_part(
            package,
            styles,
            faces,
            revisions,
            comments,
            &footnotes,
            NoteKind::Footnote,
            "w:footnote",
            "FootnoteText",
        ),
        endnotes: read_note_part(
            package,
            styles,
            faces,
            revisions,
            comments,
            &endnotes,
            NoteKind::Endnote,
            "w:endnote",
            "EndnoteText",
        ),
    }
}

/// One notes part's definitions: the separator entries state the part's rules rather than notes.
#[expect(
    clippy::too_many_arguments,
    reason = "one notes part: its package, faces, revisions, comments, kind and conventional element"
)]
pub(super) fn read_note_part(
    package: &Package<'_>,
    styles: &Styles,
    faces: &Faces,
    revisions: &RefCell<RevisionState>,
    comments: &Comments,
    part: &str,
    kind: NoteKind,
    element: &str,
    default_style: &str,
) -> NotePart {
    let Some(root) = package.tree(part) else {
        return NotePart::default();
    };
    let rels = package.targets(part);
    let mut notes = NotePart::default();
    for note in root.children_named(element) {
        match note.attribute("w:type") {
            Some("separator") => {
                notes.separator = true;
                notes.separator_custom |= separator_is_custom(note);
                continue;
            }
            Some("continuationSeparator") => {
                notes.continuation = true;
                notes.separator_custom |= separator_is_custom(note);
                continue;
            }
            _ => {}
        }
        let Some(id) = note
            .attribute("w:id")
            .map(note_id)
            .filter(|id| crate::numbering::keeps_note_definition(id, note.attribute("w:type")))
        else {
            continue;
        };
        let context = Context {
            rels: &rels,
            package,
            styles,
            faces,
            note: Some(id.clone()),
            note_kind: kind,
            table_depth: 0,
            revisions,
            fallback_still: std::cell::RefCell::new(Vec::new()),
        };
        let mut blocks = read_blocks(
            note,
            styles,
            &mut Counters::new(),
            &mut Fields::default(),
            Some(default_style),
            None,
            &context,
        );
        revisions.borrow_mut().clear_ranges();
        expand_comments(&mut blocks, comments);
        notes.defs.insert(id, blocks);
    }
    notes
}

/// Which note story a note belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum NoteKind {
    Footnote,
    Endnote,
}

/// One notes part: its definitions and whether it states a separator and a continuation separator.
#[derive(Default)]
pub(super) struct NotePart {
    pub(super) defs: HashMap<String, Vec<Block>>,
    pub(super) separator: bool,
    pub(super) continuation: bool,
    /// Whether the separator or continuation separator states content beyond its rule.
    pub(super) separator_custom: bool,
}

/// Where a document places its endnotes: at the end of the document on their own pages, or at the
/// end of the last section on its last body page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum EndnotePos {
    #[default]
    DocEnd,
    SectEnd,
}

/// The footnotes and endnotes a package states.
#[derive(Default)]
pub(super) struct NoteSet {
    pub(super) footnotes: NotePart,
    pub(super) endnotes: NotePart,
}

impl NoteSet {
    pub(super) fn part(&self, kind: NoteKind) -> &NotePart {
        match kind {
            NoteKind::Footnote => &self.footnotes,
            NoteKind::Endnote => &self.endnotes,
        }
    }
}

/// A note's drawn number: the text, the counter value it came from and the stated format when the
/// engine fell back to decimal, so a repeated reference names the same fallback its own section
/// stated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NoteNumber {
    text: String,
    value: i64,
    fallback: Option<String>,
}

/// Where a note reference was drawn: the body, a header or a footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NotePlace {
    Body,
    Header,
    Footer,
}

/// One note reference a page draws, with the section that numbers it and the height in its flow
/// it was drawn at.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NoteRef {
    pub(super) kind: NoteKind,
    pub(super) id: String,
    pub(super) section: usize,
    pub(super) place: NotePlace,
    /// The first-encounter order of the header or footer part that draws it.
    pub(super) order: Option<usize>,
    pub(super) y: f64,
}

/// The note numbering state a flow hands a boxed flow and takes back.
#[derive(Clone)]
pub(super) struct NoteState {
    base_footnote_numbering: numbering::NoteNumbering,
    base_endnote_numbering: numbering::NoteNumbering,
    footnote_numbering: numbering::NoteNumbering,
    endnote_numbering: numbering::NoteNumbering,
    footnote_next: i64,
    endnote_next: i64,
    pub(super) note_numbers: HashMap<(NoteKind, String), NoteNumber>,
    pub(super) number_plan: HashMap<(NoteKind, String), NoteNumber>,
    defined_footnotes: BTreeSet<String>,
    defined_endnotes: BTreeSet<String>,
}

impl Default for NoteState {
    fn default() -> Self {
        Self {
            base_footnote_numbering: numbering::NoteNumbering::new(true),
            base_endnote_numbering: numbering::NoteNumbering::new(false),
            footnote_numbering: numbering::NoteNumbering::new(true),
            endnote_numbering: numbering::NoteNumbering::new(false),
            footnote_next: 1,
            endnote_next: 1,
            note_numbers: HashMap::new(),
            number_plan: HashMap::new(),
            defined_footnotes: BTreeSet::new(),
            defined_endnotes: BTreeSet::new(),
        }
    }
}

impl NoteState {
    fn numbering(&self, kind: NoteKind) -> &numbering::NoteNumbering {
        match kind {
            NoteKind::Footnote => &self.footnote_numbering,
            NoteKind::Endnote => &self.endnote_numbering,
        }
    }

    fn numbering_mut(&mut self, kind: NoteKind) -> &mut numbering::NoteNumbering {
        match kind {
            NoteKind::Footnote => &mut self.footnote_numbering,
            NoteKind::Endnote => &mut self.endnote_numbering,
        }
    }

    fn next(&self, kind: NoteKind) -> i64 {
        match kind {
            NoteKind::Footnote => self.footnote_next,
            NoteKind::Endnote => self.endnote_next,
        }
    }

    fn next_mut(&mut self, kind: NoteKind) -> &mut i64 {
        match kind {
            NoteKind::Footnote => &mut self.footnote_next,
            NoteKind::Endnote => &mut self.endnote_next,
        }
    }

    fn defined(&self, kind: NoteKind) -> &BTreeSet<String> {
        match kind {
            NoteKind::Footnote => &self.defined_footnotes,
            NoteKind::Endnote => &self.defined_endnotes,
        }
    }

    pub(super) fn defined_mut(&mut self, kind: NoteKind) -> &mut BTreeSet<String> {
        match kind {
            NoteKind::Footnote => &mut self.defined_footnotes,
            NoteKind::Endnote => &mut self.defined_endnotes,
        }
    }

    /// Start from the document's settings: the numbering every section overrides.
    pub(super) fn set_base(&mut self, settings: &Settings) {
        self.base_footnote_numbering = settings.footnote_numbering.clone();
        self.base_endnote_numbering = settings.endnote_numbering.clone();
        self.footnote_numbering = settings.footnote_numbering.clone();
        self.endnote_numbering = settings.endnote_numbering.clone();
        self.footnote_next = settings.footnote_numbering.start;
        self.endnote_next = settings.endnote_numbering.start;
    }

    /// Adopt a section's note numbering: its overrides over the base settings, starting the counter
    /// at the section's stated start when this is the document's first section or the section's
    /// rule restarts each section.
    pub(super) fn adopt_section(&mut self, section: &Section, first: bool) {
        for (kind, overrides) in [
            (NoteKind::Footnote, &section.footnote_overrides),
            (NoteKind::Endnote, &section.endnote_overrides),
        ] {
            let mut numbering = match kind {
                NoteKind::Footnote => self.base_footnote_numbering.clone(),
                NoteKind::Endnote => self.base_endnote_numbering.clone(),
            };
            overrides.apply(&mut numbering);
            let start = numbering.start;
            let restart = first || numbering.restart == numbering::NoteRestart::EachSect;
            *self.numbering_mut(kind) = numbering;
            if restart {
                *self.next_mut(kind) = start;
            }
        }
    }

    /// Start a page: a counter whose rule restarts each page restarts here.
    pub(super) fn begin_page(&mut self) {
        for kind in [NoteKind::Footnote, NoteKind::Endnote] {
            if self.numbering(kind).restart == numbering::NoteRestart::EachPage {
                let start = self.numbering(kind).start;
                *self.next_mut(kind) = start;
            }
        }
    }

    /// Take the numbers a boxed flow assigned and the counter values it reached.
    pub(super) fn merge(&mut self, child: &Self) {
        for (key, value) in &child.note_numbers {
            self.note_numbers.insert(key.clone(), value.clone());
        }
        for kind in [NoteKind::Footnote, NoteKind::Endnote] {
            let next = self.next(kind).max(child.next(kind));
            *self.next_mut(kind) = next;
        }
    }

    /// Whether the package defines the note `id` of `kind`.
    pub(super) fn note_defined(&self, kind: NoteKind, id: &str) -> bool {
        self.defined(kind).contains(id)
    }

    /// The number a note is already known to draw as in this pass.
    pub(super) fn note_cached(&self, kind: NoteKind, id: &str) -> Option<NoteNumber> {
        let key = (kind, id.to_owned());
        self.number_plan
            .get(&key)
            .or_else(|| self.note_numbers.get(&key))
            .cloned()
    }

    /// Move a note kind's counter past a value already used for a note.
    fn advance_note_counter(&mut self, kind: NoteKind, value: i64) {
        let next = value.saturating_add(1);
        let counter = self.next_mut(kind);
        *counter = (*counter).max(next);
    }

    /// Take the next counter value for a note kind and move the counter past it.
    fn take_next(&mut self, kind: NoteKind) -> i64 {
        let value = self.next(kind);
        self.advance_note_counter(kind, value);
        value
    }

    /// The number a note is drawn as in this pass, assigning the next counter value if it has none,
    /// with the stated format when it fell back to decimal.
    pub(super) fn note_display(&mut self, kind: NoteKind, id: &str) -> (String, Option<String>) {
        let key = (kind, id.to_owned());
        if let Some(entry) = self.note_cached(kind, id) {
            // A number this pass has already assigned consumed its counter value; a planned number
            // only has to move the counter past itself. A repeated reference is the former, so it
            // does not consume a restarted counter a second time.
            if !self.note_numbers.contains_key(&key) {
                self.advance_note_counter(kind, entry.value);
            }
            let text = entry.text.clone();
            let fallback = entry.fallback.clone();
            self.note_numbers.insert(key, entry);
            return (text, fallback);
        }
        let value = self.take_next(kind);
        let (text, fallback) = self.numbering(kind).text_fallback(value);
        self.note_numbers.insert(
            key,
            NoteNumber {
                text: text.clone(),
                value,
                fallback: fallback.clone(),
            },
        );
        (text, fallback)
    }

    /// The number a note is measured with in a dry run: a paragraph with several references sees
    /// each successive number, so a multi-digit or roman mark is measured as it will be drawn. A
    /// repeated reference keeps the number its first reference was measured with.
    pub(super) fn note_display_dry(&mut self, kind: NoteKind, id: &str) -> String {
        let key = (kind, id.to_owned());
        let cached = self.note_cached(kind, id);
        let assigned = self.note_numbers.contains_key(&key);
        match kind {
            NoteKind::Footnote => dry_display(
                kind,
                id,
                cached,
                assigned,
                &self.footnote_numbering,
                &mut self.footnote_next,
                &mut self.note_numbers,
            ),
            NoteKind::Endnote => dry_display(
                kind,
                id,
                cached,
                assigned,
                &self.endnote_numbering,
                &mut self.endnote_next,
                &mut self.note_numbers,
            ),
        }
    }
}

/// The number a note is measured with in a dry run, advancing `next` past a planned number and
/// recording a newly assigned one in `assigned`.
fn dry_display(
    kind: NoteKind,
    id: &str,
    cached: Option<NoteNumber>,
    already_assigned: bool,
    numbering: &numbering::NoteNumbering,
    next: &mut i64,
    assigned: &mut HashMap<(NoteKind, String), NoteNumber>,
) -> String {
    let key = (kind, id.to_owned());
    if let Some(entry) = cached {
        if !already_assigned {
            *next = (*next).max(entry.value.saturating_add(1));
            assigned.insert(key, entry.clone());
        }
        return entry.text;
    }
    let value = *next;
    *next = next.saturating_add(1);
    let (text, fallback) = numbering.text_fallback(value);
    assigned.insert(
        key,
        NoteNumber {
            text: text.clone(),
            value,
            fallback,
        },
    );
    text
}

/// A paragraph measurement's note state: only the counters and the numbers this measurement
/// assigned, so measuring a paragraph does not clone the document's note tables.
pub(super) struct NoteDry<'a> {
    state: &'a NoteState,
    footnote_next: i64,
    endnote_next: i64,
    assigned: HashMap<(NoteKind, String), NoteNumber>,
}

impl<'a> NoteDry<'a> {
    pub(super) fn new(state: &'a NoteState) -> Self {
        Self {
            state,
            footnote_next: state.next(NoteKind::Footnote),
            endnote_next: state.next(NoteKind::Endnote),
            assigned: HashMap::new(),
        }
    }

    pub(super) fn note_defined(&self, kind: NoteKind, id: &str) -> bool {
        self.state.note_defined(kind, id)
    }

    pub(super) fn note_display_dry(&mut self, kind: NoteKind, id: &str) -> String {
        let key = (kind, id.to_owned());
        let own = self.assigned.get(&key).cloned();
        let already_assigned = own.is_some() || self.state.note_numbers.contains_key(&key);
        let cached = own.or_else(|| self.state.note_cached(kind, id));
        let numbering = self.state.numbering(kind);
        match kind {
            NoteKind::Footnote => dry_display(
                kind,
                id,
                cached,
                already_assigned,
                numbering,
                &mut self.footnote_next,
                &mut self.assigned,
            ),
            NoteKind::Endnote => dry_display(
                kind,
                id,
                cached,
                already_assigned,
                numbering,
                &mut self.endnote_next,
                &mut self.assigned,
            ),
        }
    }
}

/// One laid-out line of a note: its vertical extent, the items it holds, the Word state of those
/// items and the findings and faces the line drew.
struct NoteLine {
    top: f64,
    bottom: f64,
    items: Vec<Item>,
    word: Option<WordPage>,
    report: PageSlice,
}

/// One note definition laid out once at its column width, ready to split across pages, with the
/// section it was laid in and the changes and comments each of its lines carries, by line top.
struct LaidNote {
    section: usize,
    page: Page,
    word_leftover: Option<WordPage>,
    items_placed: usize,
    lines: Vec<NoteLine>,
    trailing: f64,
    revisions: Vec<(f64, RevisionMark)>,
    comments: Vec<(f64, String)>,
    refs: Vec<NoteRef>,
}

/// A prefix of a note's lines that fits the room offered, with the findings and changes it carries.
struct NoteChunk {
    lines: Vec<NoteLine>,
    top: f64,
    height: f64,
    report: PageSlice,
    word: Option<WordPage>,
    pub(super) revisions: Vec<RevisionMark>,
    pub(super) comments: Vec<String>,
}

/// A note's lines placed on one page, with the findings, faces and changes they carry.
pub(super) struct PlacedNote {
    pub(super) items: Vec<Item>,
    pub(super) report: PageSlice,
    pub(super) word: Option<WordPage>,
    pub(super) faces: Vec<usize>,
    pub(super) revisions: Vec<RevisionMark>,
    pub(super) comments: Vec<String>,
}

/// One page of a note story after the body — a footnote continuation or the endnote story — with
/// the section whose page it takes and the changes its notes drew.
pub(super) struct StoryPage {
    pub(super) section: usize,
    pub(super) page: Page,
    pub(super) revisions: Vec<RevisionMark>,
    pub(super) comments: Vec<String>,
}

/// What one note-layout pass produced: the room each body page reserves, the items placed on each
/// page, the separator rules each page draws, and the pages that follow the body.
pub(super) struct NotePass {
    pub(super) reserved: Vec<f64>,
    pub(super) page_notes: Vec<Vec<PlacedNote>>,
    pub(super) page_rules: Vec<Vec<Item>>,
    pub(super) page_revisions: Vec<Vec<RevisionMark>>,
    pub(super) page_comments: Vec<Vec<String>>,
    pub(super) story: Vec<StoryPage>,
    pub(super) endnote_unshown: usize,
    pub(super) footnote_unshown: usize,
    pub(super) notes_no_room: usize,
    pub(super) note_heights: HashMap<(NoteKind, String), f64>,
}

/// The vertical position of an item in a note flow, for grouping an item no line owns.
fn item_y(item: &Item) -> f64 {
    match item {
        Item::Text(text) => text.geometry.baseline_pt,
        Item::Rule(rule) => rule.y_pt,
        Item::Path(path) => path.y_pt,
        Item::Shape(_) => 0.0,
    }
}

/// The height the note's remaining lines and trailing room take.
fn laid_note_height(note: &LaidNote) -> f64 {
    let Some(first) = note.lines.first() else {
        return note.trailing.max(0.0);
    };
    let last_bottom = note.lines.last().map_or(first.top, |line| line.bottom);
    (last_bottom - first.top).max(0.0) + note.trailing
}

/// The page context a note definition is laid with: the page whose number its text draws. The
/// document's and section's page counts stand empty for the settle pass to fill in.
#[derive(Clone, Default)]
struct NotePage {
    number: usize,
    label: String,
}

/// Lay one note definition at `section`'s column width, with the note numbers it draws and the page
/// context `page` states.
#[expect(
    clippy::too_many_arguments,
    reason = "one note definition: its styles, faces, section, blocks, numbers, state and page"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one note definition: its flow, lines, word state and reports"
)]
fn lay_note_flow(
    styles: &Styles,
    package: &Package<'_>,
    faces: &Faces,
    ideographs: bool,
    section: &Section,
    section_index: usize,
    blocks: &[Block],
    numbers: &mut HashMap<(NoteKind, String), NoteNumber>,
    state: &mut NoteState,
    page: &NotePage,
    parent: &Page,
) -> LaidNote {
    let width = section.column();
    let mut flow = Layout::boxed(
        styles,
        package,
        section,
        section.page.left,
        0.0,
        faces,
        ideographs,
        parent,
    );
    flow.notes = std::mem::take(state);
    flow.note_flow = true;
    flow.anchors_unresolved = crate::writing::page::anchor_unresolved(true, false);
    flow.collect_line_revisions = true;
    flow.flow_section = section_index;
    flow.number = page.number;
    flow.page_label.clone_from(&page.label);
    flow.notes.note_numbers = std::mem::take(numbers);
    flow.notes.number_plan.clear();
    flow.blocks(blocks, width);
    flow.flush_anchored();
    let mut final_state = std::mem::take(&mut flow.notes);
    *numbers = std::mem::take(&mut final_state.note_numbers);
    let revisions = std::mem::take(&mut flow.line_revisions);
    let comments = std::mem::take(&mut flow.line_comments);
    let refs = std::mem::take(&mut flow.page_refs);
    let tail = flow.page.take_report();
    let height = flow.y;
    let mut reports = std::mem::take(&mut flow.line_reports).into_iter();
    let mut paired: Vec<(page::LineId, f64, f64, PageSlice)> = std::mem::take(&mut flow.line_boxes)
        .into_iter()
        .map(|(id, top, height)| {
            let report = reports
                .next()
                .map_or_else(PageSlice::default, |(_, report)| report);
            (id, top, height, report)
        })
        .collect();
    paired.sort_by(|one, other| one.1.total_cmp(&other.1));
    let boxes: Vec<(page::LineId, f64, f64)> = paired
        .iter()
        .map(|(id, top, height, _)| (*id, *top, *height))
        .collect();
    let mut lines: Vec<NoteLine> = paired
        .into_iter()
        .map(|(_, top, height, report)| NoteLine {
            top,
            bottom: top + height,
            items: Vec::new(),
            word: None,
            report,
        })
        .collect();
    let mut line_orig: Vec<Vec<usize>> = vec![Vec::new(); lines.len()];
    let mut leftover = Vec::new();
    let mut leftover_orig = Vec::new();
    for (original, item) in std::mem::take(&mut flow.page.items).into_iter().enumerate() {
        let line_id = match &item {
            Item::Text(text) => text.word.as_ref().and_then(|word| word.line_id),
            _ => None,
        };
        let index = line_id
            .and_then(|id| boxes.iter().position(|(held, _, _)| *held == id))
            .or_else(|| {
                let y = item_y(&item);
                boxes
                    .iter()
                    .position(|(_, top, height)| y >= *top - FIT && y <= top + height + FIT)
            });
        if let Some(index) = index {
            lines[index].items.push(item);
            line_orig[index].push(original);
        } else {
            leftover.push(item);
            leftover_orig.push(original);
        }
    }
    if lines.is_empty() {
        lines.push(NoteLine {
            top: 0.0,
            bottom: height.max(0.0),
            items: leftover,
            word: None,
            report: tail,
        });
        line_orig.push(leftover_orig);
    } else if let Some(last) = lines.last_mut() {
        last.report.merge(tail);
        if !leftover.is_empty() {
            last.items.extend(leftover);
            if let Some(orig) = line_orig.last_mut() {
                orig.extend(leftover_orig);
            }
        }
    }
    let mut report = flow.page;
    report.items.clear();
    for (index, line) in lines.iter_mut().enumerate() {
        let line_ids: BTreeSet<page::LineId> = line
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => text.word.as_ref().and_then(|word| word.line_id),
                _ => None,
            })
            .collect();
        line.word = report.take_word_for(&line_ids, &line_orig[index]);
    }
    let word_leftover = report.take_word_leftover();
    let last_bottom = lines.last().map_or(height, |line| line.bottom);
    // A change or comment a boxed flow inside the note absorbed stands at the flow's own position;
    // it belongs to the nearest line, so a split note reports it on the chunk that holds that line.
    let snap = |y: f64| {
        lines
            .iter()
            .map(|line| line.top)
            .min_by(|one, other| (y - one).abs().total_cmp(&(y - other).abs()))
            .unwrap_or(y)
    };
    let revisions = revisions
        .into_iter()
        .map(|(y, mark)| (snap(y), mark))
        .collect();
    let comments = comments.into_iter().map(|(y, id)| (snap(y), id)).collect();
    *state = final_state;
    LaidNote {
        section: section_index,
        page: report,
        word_leftover,
        items_placed: 0,
        lines,
        trailing: (height - last_bottom).max(0.0),
        revisions,
        comments,
        refs,
    }
}

/// Take the prefix of a note's lines that fits `available` height, forcing one line only when
/// `force` says the page is a fresh story page, so a note taller than a page still makes progress
/// without a body page ever letting a note overrun its reservation.
fn take_note_chunk(note: &mut LaidNote, available: f64, force: bool) -> Option<NoteChunk> {
    if note.lines.is_empty() || available <= FIT {
        return None;
    }
    let first_top = note.lines[0].top;
    let first_height = (note.lines[0].bottom - first_top).max(0.0);
    if !force && first_height > available + FIT {
        return None;
    }
    let mut count = 0;
    let mut end = first_top;
    for (index, line) in note.lines.iter().enumerate() {
        if line.bottom - first_top <= available + FIT {
            count = index + 1;
            end = line.bottom;
        } else {
            break;
        }
    }
    if count == 0 {
        count = 1;
        end = note.lines[0].bottom;
    }
    let mut lines: Vec<NoteLine> = note.lines.drain(..count).collect();
    let mut height = (end - first_top).max(0.0);
    if note.lines.is_empty() {
        height += note.trailing;
    }
    let mut word: Option<WordPage> = None;
    let mut items_before = 0;
    let chunk_offset = note.items_placed;
    let mut report = PageSlice::default();
    for line in &mut lines {
        let count = line.items.len();
        report.merge(std::mem::take(&mut line.report));
        if let Some(mut line_word) = line.word.take() {
            line_word.shift_inlines(items_before);
            if let Some(word) = &mut word {
                word.merge(line_word);
            } else {
                word = Some(line_word);
            }
        }
        items_before += count;
    }
    note.items_placed = note.items_placed.saturating_add(items_before);
    if note.lines.is_empty()
        && let Some(mut leftover) = note.word_leftover.take()
    {
        leftover.rebase_inlines(chunk_offset);
        if let Some(word) = &mut word {
            word.merge(leftover);
        } else {
            word = Some(leftover);
        }
    }
    let on_chunk = |y: f64| lines.iter().any(|line| (y - line.top).abs() <= FIT);
    let (chunk_revisions, rest_revisions): (Vec<_>, Vec<_>) = std::mem::take(&mut note.revisions)
        .into_iter()
        .partition(|(y, _)| on_chunk(*y));
    note.revisions = rest_revisions;
    let (chunk_comments, rest_comments): (Vec<_>, Vec<_>) = std::mem::take(&mut note.comments)
        .into_iter()
        .partition(|(y, _)| on_chunk(*y));
    note.comments = rest_comments;
    Some(NoteChunk {
        lines,
        top: first_top,
        height,
        report,
        word,
        revisions: chunk_revisions.into_iter().map(|(_, mark)| mark).collect(),
        comments: chunk_comments.into_iter().map(|(_, id)| id).collect(),
    })
}

/// Translate a note chunk's items to `target_top` and mark them as note flow.
fn place_note_chunk(chunk: NoteChunk, target_top: f64) -> PlacedNote {
    let dy = target_top - chunk.top;
    let mut items = Vec::new();
    let mut faces = Vec::new();
    for line in chunk.lines {
        for mut item in line.items {
            if let Item::Text(text) = &mut item {
                text.word_mut().flow = page::Flow::Notes;
                if let Some(shape) = &text.shape {
                    for segment in &shape.drawn.segments {
                        if !faces.contains(&segment.face) {
                            faces.push(segment.face);
                        }
                    }
                }
            }
            page::translate(&mut item, 0.0, dy);
            items.push(item);
        }
    }
    PlacedNote {
        items,
        report: chunk.report,
        word: chunk.word,
        faces,
        revisions: chunk.revisions,
        comments: chunk.comments,
    }
}

/// Place a laid note chunk on `page`.
pub(super) fn place_note(page: &mut Page, placed: PlacedNote, faces: &Faces) {
    let offset = page.items.len();
    for item in placed.items {
        page.push(item);
    }
    page.absorb_report_at(faces, placed.report);
    for id in placed.faces {
        page.use_face(faces, id);
    }
    page.absorb_word_at(placed.word, offset);
}

/// A separator rule at `y` across the stated length, narrowed to the column.
fn note_rule(section: &Section, y: f64) -> Item {
    let length = vocabulary()
        .render
        .note_separator_length_pt
        .min(section.column());
    Item::Rule(Rule {
        x_pt: section.page.left,
        y_pt: y,
        width_pt: length,
        height_pt: vocabulary().render.note_rule_pt,
        colour: rgb(vocabulary().render.note_rule_colour),
        transform: None,
        restate: None,
    })
}

/// Which notes a chunk may take: one laid in `section`, or one whose geometry can stand on the
/// page `target` belongs to.
#[derive(Clone, Copy)]
enum ChunkScope<'a> {
    Section(usize),
    Compatible {
        specs: &'a [Section],
        target: &'a Section,
    },
}

/// Take as many of the queued notes' chunks as fit `available` height, forcing one line when
/// `force` says a story page must make progress.
fn take_chunks(
    queue: &mut VecDeque<LaidNote>,
    available: f64,
    force: bool,
    scope: ChunkScope<'_>,
) -> Vec<NoteChunk> {
    let mut chunks = Vec::new();
    let mut used = 0.0;
    while let Some(front) = queue.front_mut() {
        let allowed = match scope {
            ChunkScope::Section(section) => front.section == section,
            ChunkScope::Compatible { specs, target } => specs
                .get(front.section)
                .is_none_or(|origin| compatible(origin, target)),
        };
        if !allowed {
            break;
        }
        let room = available - used;
        let Some(chunk) = take_note_chunk(front, room, force) else {
            break;
        };
        used += chunk.height;
        chunks.push(chunk);
        if front.lines.is_empty() {
            queue.pop_front();
        } else {
            break;
        }
    }
    chunks
}

/// Place as much of the queued notes on a body page as its room allows, answering the notes
/// placed, the separator rule drawn and the room the page reserves; `None` when nothing fits.
#[expect(
    clippy::too_many_arguments,
    reason = "one body page's note room: its section, geometry, body and reference bounds and state"
)]
fn place_body_notes(
    queue: &mut VecDeque<LaidNote>,
    section: &Section,
    specs: &[Section],
    page_bottom: f64,
    body_top: f64,
    min_body: f64,
    ref_bottom: Option<f64>,
    existing: f64,
    has_rule: bool,
) -> Option<(Vec<PlacedNote>, Option<Item>, f64)> {
    let gap = vocabulary().render.note_gap_pt;
    let rule = vocabulary().render.note_rule_pt;
    let sep_height = if has_rule { gap + rule } else { 0.0 };
    let want: f64 = queue
        .iter()
        .take_while(|note| {
            specs
                .get(note.section)
                .is_none_or(|origin| compatible(origin, section))
        })
        .map(laid_note_height)
        .sum::<f64>()
        + sep_height;
    // The room the page may give the notes: below the last body line that names one, or below one
    // body line when the page only continues notes from an earlier page.
    let cap = ref_bottom.filter(|bottom| *bottom > 0.0).map_or_else(
        || (page_bottom - body_top - min_body - existing).max(0.0),
        |ref_bottom| (page_bottom - ref_bottom - existing).max(0.0),
    );
    let available = (want.min(cap) - sep_height).max(0.0);
    let chunks = take_chunks(
        queue,
        available,
        false,
        ChunkScope::Compatible {
            specs,
            target: section,
        },
    );
    if chunks.is_empty() {
        return None;
    }
    let used: f64 = chunks.iter().map(|chunk| chunk.height).sum();
    let note_top = page_bottom - existing - used;
    let mut at = note_top;
    let notes = chunks
        .into_iter()
        .map(|chunk| {
            let height = chunk.height;
            let placed = place_note_chunk(chunk, at);
            at += height;
            placed
        })
        .collect();
    let rule_item = has_rule.then(|| note_rule(section, note_top - gap - rule));
    let reserved = existing + used + if has_rule { sep_height } else { 0.0 };
    Some((notes, rule_item, reserved))
}

/// Build one page of a note story from the notes queued, continuing the line ids of the page
/// before it and drawing a separator rule at its top when `has_rule` states one; `None` when
/// nothing fits.
fn build_story_page(
    queue: &mut VecDeque<LaidNote>,
    story: &[StoryPage],
    pages: &[Page],
    faces: &Faces,
    specs: &[Section],
    section_index: usize,
    has_rule: bool,
) -> Option<StoryPage> {
    let section = specs.get(section_index).unwrap_or(&specs[0]);
    let width = section.page.width;
    let height = section.page.height;
    let top = section.page.top;
    let page_bottom = height - section.page.bottom;
    let sep_height = if has_rule {
        vocabulary().render.note_gap_pt + vocabulary().render.note_rule_pt
    } else {
        0.0
    };
    let available = (page_bottom - top - sep_height).max(0.0);
    let chunks = take_chunks(queue, available, true, ChunkScope::Section(section_index));
    if chunks.is_empty() {
        return None;
    }
    let mut page = match story.last() {
        Some(last) => last.page.continuing_line_ids(width, height),
        None => pages.last().map_or_else(
            || Page::new(width, height),
            |last| last.continuing_line_ids(width, height),
        ),
    };
    if has_rule {
        page.push(note_rule(section, top));
    }
    let mut at = top + sep_height;
    let mut revisions = Vec::new();
    let mut comments = Vec::new();
    for chunk in chunks {
        let height = chunk.height;
        let mut placed = place_note_chunk(chunk, at);
        revisions.append(&mut placed.revisions);
        comments.append(&mut placed.comments);
        place_note(&mut page, placed, faces);
        at += height;
    }
    Some(StoryPage {
        section: section_index,
        page,
        revisions,
        comments,
    })
}

/// The note line naming a reference to a note the document does not define.
pub(super) fn undefined_note(kind: NoteKind, id: &str) -> String {
    let word = match kind {
        NoteKind::Footnote => vocabulary().marks.get("docx_note_kind_footnote"),
        NoteKind::Endnote => vocabulary().marks.get("docx_note_kind_endnote"),
    };
    vocabulary().marks.format(
        "render_note_undefined",
        &[("kind", word), ("id", &crate::support::fault_text(id))],
    )
}

/// The per-document inputs one note-layout pass reads.
#[derive(Clone, Copy)]
pub(super) struct NoteInputs<'a> {
    pub(super) styles: &'a Styles,
    pub(super) package: &'a Package<'a>,
    pub(super) faces: &'a Faces,
    pub(super) ideographs: bool,
    pub(super) specs: &'a [Section],
    pub(super) note_set: &'a NoteSet,
    pub(super) numbers: &'a HashMap<(NoteKind, String), NoteNumber>,
    pub(super) state: &'a NoteState,
    pub(super) pages: &'a [Page],
    pub(super) page_meta: &'a [PageMeta],
    pub(super) body_tops: &'a [f64],
    pub(super) body_bottoms: &'a [f64],
    pub(super) first_line_heights: &'a [f64],
    pub(super) ref_bottoms: &'a [f64],
    pub(super) refs: &'a [Vec<NoteRef>],
    pub(super) endnote_pos: EndnotePos,
}

/// Whether a note laid at `origin`'s width and left edge can stand on a page of `target`.
fn compatible(origin: &Section, target: &Section) -> bool {
    (origin.page.width - target.page.width).abs() <= FIT
        && (origin.page.height - target.page.height).abs() <= FIT
        && (origin.page.left - target.page.left).abs() <= FIT
        && (origin.column() - target.column()).abs() <= FIT
}

/// The per-page lists one note-layout pass fills.
struct NotePages {
    notes: Vec<Vec<PlacedNote>>,
    rules: Vec<Vec<Item>>,
    revisions: Vec<Vec<RevisionMark>>,
    comments: Vec<Vec<String>>,
    reserved: Vec<f64>,
}

impl NotePages {
    fn new(pages: usize) -> Self {
        Self {
            notes: (0..pages).map(|_| Vec::new()).collect(),
            rules: (0..pages).map(|_| Vec::new()).collect(),
            revisions: (0..pages).map(|_| Vec::new()).collect(),
            comments: (0..pages).map(|_| Vec::new()).collect(),
            reserved: vec![0.0; pages],
        }
    }
}

/// Apply one body page's placed notes, rule and reserved room to the pass's per-page lists.
fn apply_page_notes(
    index: usize,
    notes: Vec<PlacedNote>,
    rule_item: Option<Item>,
    reserved_total: f64,
    pages: &mut NotePages,
) {
    for mut placed in notes {
        pages.revisions[index].append(&mut placed.revisions);
        pages.comments[index].append(&mut placed.comments);
        pages.notes[index].push(placed);
    }
    if let Some(rule_item) = rule_item {
        pages.rules[index].push(rule_item);
    }
    pages.reserved[index] = reserved_total;
}

/// Build story pages from `queue` until it is empty, `has_rule` states whether the next page draws
/// a separator rule, or the document's page bound is reached.
fn lay_story_pages(
    queue: &mut VecDeque<LaidNote>,
    story: &mut Vec<StoryPage>,
    pages: &[Page],
    faces: &Faces,
    specs: &[Section],
    max_pages: usize,
    mut has_rule: impl FnMut() -> bool,
) {
    while !queue.is_empty() && pages.len() + story.len() < max_pages {
        let Some(section_index) = queue.front().map(|note| note.section) else {
            break;
        };
        let rule = has_rule();
        let Some(story_page) =
            build_story_page(queue, story, pages, faces, specs, section_index, rule)
        else {
            break;
        };
        story.push(story_page);
    }
}

/// Lay the footnotes on the body pages, continuing notes onto pages after the body, and the
/// endnotes on their own pages or the last body page, without touching the body pages' items: the
/// caller applies the result when the pass settles.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over a document's notes: its parts, faces, page geometry and references"
)]
pub(super) fn layout_notes(inputs: &NoteInputs<'_>) -> NotePass {
    let NoteInputs {
        styles,
        package,
        faces,
        ideographs,
        specs,
        note_set,
        numbers,
        state,
        pages,
        page_meta,
        body_tops,
        body_bottoms,
        first_line_heights,
        ref_bottoms,
        refs,
        endnote_pos,
    } = *inputs;
    let mut applied = NotePages::new(pages.len());
    let mut number_map = numbers.clone();
    let mut number_state = state.clone();
    let mut queue: VecDeque<LaidNote> = VecDeque::new();
    let mut stuck: Vec<LaidNote> = Vec::new();
    let mut note_heights: HashMap<(NoteKind, String), f64> = HashMap::new();
    let mut placed_ids: BTreeSet<(NoteKind, String)> = BTreeSet::new();
    let mut referenced_footnotes: BTreeSet<String> = BTreeSet::new();
    let footnotes = &note_set.footnotes;
    for (page_index, page) in pages.iter().enumerate() {
        let section_index = page_meta.get(page_index).map_or(0, |meta| meta.section);
        let section = specs.get(section_index).unwrap_or(&specs[0]);
        let page_bottom = section.page.height - section.page.bottom;
        let body_top = body_tops
            .get(page_index)
            .copied()
            .unwrap_or(section.page.top);
        let note_page = NotePage {
            number: page_index + 1,
            label: page_meta
                .get(page_index)
                .map_or_else(|| (page_index + 1).to_string(), |meta| meta.label.clone()),
        };
        let mut scratch = page.continuing_line_ids(section.page.width, section.page.height);
        scratch.share_budget(page);
        let carried = queue.len();
        for reference in refs.get(page_index).into_iter().flatten() {
            if reference.kind != NoteKind::Footnote {
                continue;
            }
            let mut pending = VecDeque::new();
            pending.push_back((reference.id.clone(), section_index));
            while let Some((id, ref_section)) = pending.pop_front() {
                referenced_footnotes.insert(id.clone());
                if placed_ids.contains(&(NoteKind::Footnote, id.clone()))
                    || !footnotes.defs.contains_key(&id)
                {
                    continue;
                }
                placed_ids.insert((NoteKind::Footnote, id.clone()));
                let blocks = &footnotes.defs[&id];
                let origin = specs.get(ref_section).unwrap_or(section);
                let note = lay_note_flow(
                    styles,
                    package,
                    faces,
                    ideographs,
                    origin,
                    ref_section,
                    blocks,
                    &mut number_map,
                    &mut number_state,
                    &note_page,
                    &scratch,
                );
                scratch = note
                    .page
                    .continuing_line_ids(section.page.width, section.page.height);
                scratch.share_budget(page);
                note_heights.insert((NoteKind::Footnote, id.clone()), laid_note_height(&note));
                for nested in &note.refs {
                    if nested.kind == NoteKind::Footnote {
                        referenced_footnotes.insert(nested.id.clone());
                        pending.push_back((nested.id.clone(), nested.section));
                    }
                }
                queue.push_back(note);
            }
        }
        // A note laid at an earlier section's width or left edge cannot stand on this page: it
        // waits for a story page of its own section's geometry, while this section's own notes
        // still take the room the page offers.
        let mut compatible_queue = VecDeque::new();
        let mut drained = 0;
        while let Some(note) = queue.pop_front() {
            if specs
                .get(note.section)
                .is_none_or(|origin| compatible(origin, section))
            {
                compatible_queue.push_back(note);
            } else {
                stuck.push(note);
                drained += 1;
            }
        }
        queue = compatible_queue;
        if queue.is_empty() {
            continue;
        }
        let continuation = carried > drained;
        let has_rule = if continuation {
            footnotes.continuation || footnotes.separator
        } else {
            footnotes.separator
        };
        let min_body = first_line_heights
            .get(page_index)
            .copied()
            .unwrap_or(0.0)
            .max(FIT);
        let Some((notes, rule_item, reserved_total)) = place_body_notes(
            &mut queue,
            section,
            specs,
            page_bottom,
            body_top,
            min_body,
            ref_bottoms.get(page_index).copied(),
            0.0,
            has_rule,
        ) else {
            continue;
        };
        apply_page_notes(page_index, notes, rule_item, reserved_total, &mut applied);
    }
    // Notes the body pages could not hold continue on pages of their own after the body, on the
    // page geometry of the section each note was laid in.
    let mut queue: VecDeque<LaidNote> = stuck.into_iter().chain(queue).collect();
    let max_pages = vocabulary().render.pages_max;
    let mut story: Vec<StoryPage> = Vec::new();
    lay_story_pages(
        &mut queue,
        &mut story,
        pages,
        faces,
        specs,
        max_pages,
        || footnotes.continuation || footnotes.separator,
    );
    let mut notes_no_room = queue.len();
    // The endnote story: referenced endnotes in reference order, on the last body page when the
    // document states `sectEnd`, and on pages of their own after it otherwise.
    let mut endnote_order: Vec<String> = Vec::new();
    let mut endnote_seen: BTreeSet<String> = BTreeSet::new();
    for page_refs in refs {
        for reference in page_refs {
            if reference.kind == NoteKind::Endnote && endnote_seen.insert(reference.id.clone()) {
                endnote_order.push(reference.id.clone());
            }
        }
    }
    let endnotes = &note_set.endnotes;
    let endnote_unshown = endnotes
        .defs
        .keys()
        .filter(|id| !endnote_seen.contains(*id))
        .count();
    if !endnote_order.is_empty() {
        let section_index = specs.len().saturating_sub(1);
        let section = specs.get(section_index).unwrap_or(&specs[0]);
        let width = section.page.width;
        let height = section.page.height;
        let endnote_page = if endnote_pos == EndnotePos::SectEnd && !pages.is_empty() {
            let last = pages.len() - 1;
            NotePage {
                number: last + 1,
                label: page_meta
                    .get(last)
                    .map_or_else(|| (last + 1).to_string(), |meta| meta.label.clone()),
            }
        } else {
            let printed = page_meta
                .last()
                .map_or(0, |meta| meta.printed)
                .saturating_add(1);
            let (label, _) = numbering::page_label(printed, section.numbering.format.as_deref());
            NotePage {
                number: pages.len() + 1,
                label,
            }
        };
        let mut queue: VecDeque<LaidNote> = VecDeque::new();
        let mut scratch = match story.last() {
            Some(last) => last.page.continuing_line_ids(width, height),
            None => pages.last().map_or_else(
                || Page::new(width, height),
                |page| page.continuing_line_ids(width, height),
            ),
        };
        if let Some(last) = story.last() {
            scratch.share_budget(&last.page);
        } else if let Some(last) = pages.last() {
            scratch.share_budget(last);
        }
        for id in &endnote_order {
            let Some(blocks) = endnotes.defs.get(id) else {
                continue;
            };
            let note = lay_note_flow(
                styles,
                package,
                faces,
                ideographs,
                section,
                section_index,
                blocks,
                &mut number_map,
                &mut number_state,
                &endnote_page,
                &scratch,
            );
            scratch = note.page.continuing_line_ids(width, height);
            if let Some(last) = story.last() {
                scratch.share_budget(&last.page);
            } else if let Some(last) = pages.last() {
                scratch.share_budget(last);
            }
            queue.push_back(note);
        }
        let mut first = true;
        if endnote_pos == EndnotePos::SectEnd && !pages.is_empty() {
            let last = pages.len() - 1;
            let last_section = specs
                .get(page_meta.get(last).map_or(0, |meta| meta.section))
                .unwrap_or(&specs[0]);
            if compatible(section, last_section) {
                let page_bottom = last_section.page.height - last_section.page.bottom;
                let body_top = body_tops
                    .get(last)
                    .copied()
                    .unwrap_or(last_section.page.top);
                let existing = applied.reserved[last];
                let has_rule = endnotes.separator;
                let min_body = first_line_heights
                    .get(last)
                    .copied()
                    .unwrap_or(0.0)
                    .max(FIT);
                let body_bottom = body_bottoms.get(last).copied().unwrap_or(body_top);
                if let Some((notes, rule_item, reserved_total)) = place_body_notes(
                    &mut queue,
                    last_section,
                    specs,
                    page_bottom,
                    body_top,
                    min_body,
                    Some(body_bottom),
                    existing,
                    has_rule,
                ) {
                    apply_page_notes(last, notes, rule_item, reserved_total, &mut applied);
                    first = false;
                }
            }
        }
        lay_story_pages(
            &mut queue,
            &mut story,
            pages,
            faces,
            specs,
            max_pages,
            || {
                let has_rule = if first {
                    endnotes.separator
                } else {
                    endnotes.continuation || endnotes.separator
                };
                first = false;
                has_rule
            },
        );
        notes_no_room += queue.len();
    }
    let footnote_unshown = footnotes
        .defs
        .keys()
        .filter(|id| !referenced_footnotes.contains(*id))
        .count();
    NotePass {
        reserved: applied.reserved,
        page_notes: applied.notes,
        page_rules: applied.rules,
        page_revisions: applied.revisions,
        page_comments: applied.comments,
        story,
        endnote_unshown,
        footnote_unshown,
        notes_no_room,
        note_heights,
    }
}

/// The numbers each referenced note is drawn as, in reference order, honouring each section's
/// format and restart rule.
pub(super) fn note_numbers(
    specs: &[Section],
    settings: &Settings,
    note_set: &NoteSet,
    refs: &[Vec<NoteRef>],
    page_meta: &[PageMeta],
) -> HashMap<(NoteKind, String), NoteNumber> {
    let mut state = NoteState::default();
    state.set_base(settings);
    let mut current_section = 0;
    if let Some(section) = specs.first() {
        state.adopt_section(section, true);
    }
    for (page_index, page_refs) in refs.iter().enumerate() {
        let page_section = page_meta.get(page_index).map_or(0, |meta| meta.section);
        if page_section != current_section {
            state.adopt_section(specs.get(page_section).unwrap_or(&specs[0]), false);
            current_section = page_section;
        }
        state.begin_page();
        for reference in page_refs {
            if reference.place != NotePlace::Body {
                continue;
            }
            if reference.section != current_section {
                state.adopt_section(specs.get(reference.section).unwrap_or(&specs[0]), false);
                current_section = reference.section;
            }
            if !note_set
                .part(reference.kind)
                .defs
                .contains_key(&reference.id)
            {
                continue;
            }
            if state.note_cached(reference.kind, &reference.id).is_some() {
                continue;
            }
            state.note_display(reference.kind, &reference.id);
        }
    }
    // The reading walks the body, then every header part, then every footer part, all after the
    // body's last section has been adopted.
    let last_section = specs.len().saturating_sub(1);
    if current_section != last_section {
        state.adopt_section(specs.get(last_section).unwrap_or(&specs[0]), false);
    }
    for place in [NotePlace::Header, NotePlace::Footer] {
        let mut furniture_refs: Vec<&NoteRef> = refs
            .iter()
            .flatten()
            .filter(|reference| reference.place == place)
            .collect();
        furniture_refs.sort_by_key(|reference| reference.order.unwrap_or(usize::MAX));
        for reference in furniture_refs {
            if !note_set
                .part(reference.kind)
                .defs
                .contains_key(&reference.id)
            {
                continue;
            }
            if state.note_cached(reference.kind, &reference.id).is_some() {
                continue;
            }
            state.note_display(reference.kind, &reference.id);
        }
    }
    state.note_numbers
}

/// Add a note reference to `refs` once, keeping first-encounter order.
fn push_note_ref(
    refs: &mut Vec<NoteRef>,
    seen: &mut BTreeSet<(NoteKind, String)>,
    kind: NoteKind,
    id: &str,
    section: usize,
) {
    if seen.insert((kind, id.to_owned())) {
        refs.push(NoteRef {
            kind,
            id: id.to_owned(),
            section,
            place: NotePlace::Body,
            order: None,
            y: 0.0,
        });
    }
}

/// The note references `blocks` draw, in encounter order, each once.
fn note_refs_in_blocks(
    blocks: &[Block],
    refs: &mut Vec<NoteRef>,
    seen: &mut BTreeSet<(NoteKind, String)>,
    section: usize,
) {
    for block in blocks {
        match block {
            Block::Paragraph(paragraph) => {
                for piece in &paragraph.items {
                    match piece {
                        Piece::Footnote(id, _) => {
                            push_note_ref(refs, seen, NoteKind::Footnote, id, section);
                        }
                        Piece::Endnote(id, _) => {
                            push_note_ref(refs, seen, NoteKind::Endnote, id, section);
                        }
                        Piece::Box(text_box) => {
                            note_refs_in_blocks(&text_box.blocks, refs, seen, section);
                        }
                        Piece::Shape(shape) => {
                            for part in &shape.parts {
                                if let Some(blocks) = &part.text {
                                    note_refs_in_blocks(blocks, refs, seen, section);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Block::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        note_refs_in_blocks(&cell.blocks, refs, seen, section);
                    }
                }
            }
        }
    }
}

/// Record the note references the page's own header and footer draw, so a body reference to a note
/// already introduced there reserves no room.
pub(super) fn seed_furniture_refs(
    layout: &mut Layout<'_>,
    section_index: usize,
    first: bool,
    printed: u64,
) {
    let Some(furniture) = layout.furniture.get(section_index) else {
        return;
    };
    let (header, footer) = furniture.of(first, printed);
    let mut refs = Vec::new();
    let mut seen = BTreeSet::new();
    note_refs_in_blocks(header, &mut refs, &mut seen, section_index);
    note_refs_in_blocks(footer, &mut refs, &mut seen, section_index);
    for reference in refs {
        layout.all_refs_seen.insert((reference.kind, reference.id));
    }
}

/// Append to each page's carried references the note references its header and footer draw, after
/// the body's own references, and answer the references those furniture blocks hold.
pub(super) fn carry_furniture_refs(
    layout: &mut Layout<'_>,
    furniture: &[Furniture],
) -> BTreeSet<(NoteKind, String)> {
    let mut seen = BTreeSet::new();
    for index in 0..layout.pages.len() {
        let meta = layout.page_meta.get(index);
        let section = meta.map_or(0, |meta| meta.section);
        let Some(furniture) = furniture.get(section) else {
            continue;
        };
        let first = meta.is_some_and(|meta| meta.page_in_section == 0);
        let printed = meta.map_or(0, |meta| meta.printed);
        let (header, footer) = furniture.of(first, printed);
        let (header_order, footer_order) = furniture.orders(first, printed);
        let mut refs = Vec::new();
        let mut local_seen = BTreeSet::new();
        note_refs_in_blocks(header, &mut refs, &mut local_seen, section);
        let header_count = refs.len();
        note_refs_in_blocks(footer, &mut refs, &mut local_seen, section);
        if refs.is_empty() {
            continue;
        }
        for (index, reference) in refs.iter_mut().enumerate() {
            let header = index < header_count;
            reference.place = if header {
                NotePlace::Header
            } else {
                NotePlace::Footer
            };
            reference.order = Some(if header { header_order } else { footer_order });
            seen.insert((reference.kind, reference.id.clone()));
        }
        if let Some(target) = layout.carried_refs.get_mut(index) {
            target.extend(refs);
        }
    }
    seen
}
