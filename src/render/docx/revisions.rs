use super::{HashMap, HashSet, Look, page, rgb, vocabulary};

/// The note line for the unaccepted changes a page drew, or `None` when it drew none.
pub(super) fn revision_note(revisions: &[&RevisionMark]) -> Option<String> {
    if revisions.is_empty() {
        return None;
    }
    let count = revisions.len();
    let mut authors: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for revision in revisions {
        if let Some(author) = revision
            .author
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            let author = crate::support::fault_text(author);
            if seen.insert(author.clone()) {
                authors.push(author);
            }
        }
    }
    let count_text = count.to_string();
    let plural = crate::support::plural(count);
    if authors.is_empty() {
        return Some(vocabulary().marks.format(
            "render_revision_note",
            &[("count", &count_text), ("s", plural)],
        ));
    }
    let max = vocabulary().render.report_names_max;
    let (listed, rest) = crate::support::capped(authors, max);
    let mut list = listed.join(", ");
    if !rest.is_empty() {
        list.push_str(
            &vocabulary()
                .marks
                .format("render_names_more", &[("count", &rest.len().to_string())]),
        );
    }
    Some(vocabulary().marks.format(
        "render_revision_note_authors",
        &[("count", &count_text), ("s", plural), ("list", &list)],
    ))
}

/// What kind of unaccepted change a revision states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RevisionKind {
    Insertion,
    Deletion,
    MoveFrom,
    MoveTo,
    Formatting,
}

/// One unaccepted change as the page draws it: its identity for counting, its kind, its author and
/// the colour the author's mark is drawn in.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RevisionMark {
    pub(super) id: usize,
    pub(super) kind: RevisionKind,
    pub(super) author: Option<String>,
    pub(super) colour: page::Colour,
}

/// The revisions a document read met: the author colours assigned in first-appearance order, the
/// next identity, and the revision containers open around the content being read.
#[derive(Clone, Default)]
pub(super) struct RevisionState {
    /// The colour each named author is drawn in, assigned the next palette entry on first
    /// appearance.
    colours: HashMap<String, page::Colour>,
    pub(super) next_id: usize,
    pub(super) active: Vec<RevisionMark>,
    /// The move range markers open, by their `w:id`, with the mark each raised.
    ranges: HashMap<String, usize>,
}

impl RevisionState {
    /// The colour a named author is drawn in, assigning the next palette entry on first appearance.
    pub(super) fn colour(&mut self, author: Option<&str>) -> page::Colour {
        let Some(author) = author.map(str::trim).filter(|author| !author.is_empty()) else {
            return rgb(vocabulary().render.revision_anonymous_colour);
        };
        if let Some(&colour) = self.colours.get(author) {
            return colour;
        }
        let palette = &vocabulary().render.revision_palette;
        let colour = if palette.is_empty() {
            rgb(vocabulary().render.revision_anonymous_colour)
        } else {
            rgb(palette[self.colours.len() % palette.len()])
        };
        self.colours.insert(author.to_owned(), colour);
        colour
    }

    /// A new revision mark, without making it the active container.
    pub(super) fn start(&mut self, kind: RevisionKind, author: Option<&str>) -> RevisionMark {
        let author = author.map(str::trim).filter(|author| !author.is_empty());
        let colour = self.colour(author);
        let id = self.next_id;
        self.next_id += 1;
        RevisionMark {
            id,
            kind,
            author: author.map(str::to_owned),
            colour,
        }
    }

    /// Open a revision container and answer its mark.
    pub(super) fn enter(&mut self, kind: RevisionKind, author: Option<&str>) -> RevisionMark {
        let mark = self.start(kind, author);
        self.active.push(mark.clone());
        mark
    }

    pub(super) fn leave(&mut self) {
        self.active.pop();
    }

    /// Open a move range marker: the content up to its matching end is that half of the move. A
    /// duplicate id closes the range it named before, so no mark is left open that nothing closes.
    pub(super) fn enter_range(&mut self, range: &str, kind: RevisionKind, author: Option<&str>) {
        self.leave_range(range);
        let mark = self.enter(kind, author);
        self.ranges.insert(range.to_owned(), mark.id);
    }

    /// Close a move range marker, taking the mark it raised out of the open revisions.
    pub(super) fn leave_range(&mut self, range: &str) {
        if let Some(id) = self.ranges.remove(range)
            && let Some(index) = self.active.iter().rposition(|held| held.id == id)
        {
            self.active.remove(index);
        }
    }

    pub(super) fn current(&self) -> Option<RevisionMark> {
        self.active.last().cloned()
    }

    /// Drop the move range markers still open at a part's end, so a range the part never closed
    /// marks nothing in the next part.
    pub(super) fn clear_ranges(&mut self) {
        for id in self.ranges.drain().map(|(_, id)| id) {
            if let Some(index) = self.active.iter().rposition(|held| held.id == id) {
                self.active.remove(index);
            }
        }
    }
}

/// The revision kind an element's name states.
pub(super) fn revision_kind(name: &str) -> RevisionKind {
    match name {
        "w:ins" => RevisionKind::Insertion,
        "w:del" => RevisionKind::Deletion,
        "w:moveTo" => RevisionKind::MoveTo,
        _ => RevisionKind::MoveFrom,
    }
}

/// Draw a run in its revision's mark: an insertion underlined and a deletion struck through, each in
/// the revision's colour.
pub(super) fn apply_revision(look: &mut Look, mark: &RevisionMark) {
    look.revision = Some(mark.clone());
    match mark.kind {
        RevisionKind::Insertion | RevisionKind::MoveTo => {
            look.underline = page::UnderlineStyle::Single;
            look.underline_colour = Some(mark.colour);
            look.underline_fallback = None;
        }
        RevisionKind::Deletion | RevisionKind::MoveFrom => {
            look.strike = page::StrikeStyle::Single;
            look.strike_colour = Some(mark.colour);
        }
        RevisionKind::Formatting => {}
    }
}
