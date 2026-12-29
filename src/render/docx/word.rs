//! The Word arm's own page, run and decoration state, and the operations only it uses.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::font::order::Direction;
use crate::font::set::Faces;
use crate::vocabulary::vocabulary;

use crate::render::page::{
    FaceBudget, Flow, Item, LineId, Page, PageSlice, Rule, Text, clipped, dash_spans, noted, shape,
    share_across, spaces_f64, translate,
};
use crate::writing::page::FIT;

/// The half-width shift of a centered line when a page count standing on it grows.
const CENTER_SHIFT: f64 = 0.5;

/// Where a rule or run stands relative to the page-count field that grew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Before,
    Field,
    After,
}

/// How one line's runs move when a page count standing on it grows, as multiples of the growth.
#[derive(Clone, Copy, Debug)]
enum RestateShift {
    Fixed {
        before: f64,
        field: f64,
        following: f64,
        rtl: bool,
    },
    Justified {
        left: f64,
        right: f64,
        slack: f64,
        total_spaces: usize,
        direction: Direction,
        /// The width the line's spaces have to shrink into before they would close up.
        space_room: f64,
    },
}

/// How a line's runs keep their edge when a page count standing on it grows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RestateAlign {
    Left,
    Right,
    Center,
    Justified,
}

/// A line's placement, enough to move its runs when a page count grows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RestateLayout {
    align: RestateAlign,
    direction: Direction,
    left: f64,
    right: f64,
    slack: f64,
    total_spaces: usize,
    space_room: f64,
}

impl RestateLayout {
    pub(crate) fn new(
        align: RestateAlign,
        direction: Direction,
        left: f64,
        right: f64,
        slack: f64,
        total_spaces: usize,
    ) -> Self {
        Self {
            align,
            direction,
            left,
            right,
            slack,
            total_spaces,
            space_room: 0.0,
        }
    }

    /// State the width the line's spaces can shrink by before they would close up.
    pub(crate) fn with_space_room(mut self, space_room: f64) -> Self {
        self.space_room = space_room;
        self
    }

    fn shift(self) -> RestateShift {
        let rtl = self.direction == Direction::Rtl;
        let (before, field, following) = match (self.align, rtl) {
            (RestateAlign::Left, false) => (0.0, 0.0, 1.0),
            (RestateAlign::Right, false) => (-1.0, -1.0, 0.0),
            (RestateAlign::Center, false) => (-CENTER_SHIFT, -CENTER_SHIFT, CENTER_SHIFT),
            (RestateAlign::Left, true) => (0.0, -1.0, -1.0),
            (RestateAlign::Right, true) => (1.0, 0.0, 0.0),
            (RestateAlign::Center, true) => (CENTER_SHIFT, -CENTER_SHIFT, -CENTER_SHIFT),
            (RestateAlign::Justified, _) => {
                return RestateShift::Justified {
                    left: self.left,
                    right: self.right,
                    slack: self.slack,
                    total_spaces: self.total_spaces,
                    direction: self.direction,
                    space_room: self.space_room,
                };
            }
        };
        RestateShift::Fixed {
            before,
            field,
            following,
            rtl,
        }
    }
}

/// Where an inline item stands on a line: the line it belongs to, its logical place and the
/// inter-word spaces before it.
#[derive(Clone, Debug)]
pub(crate) struct InlinePlace {
    pub(crate) line: LineId,
    pub(crate) order: Option<u32>,
    pub(crate) spaces: usize,
}

/// One inline item of a line — an equation, a picture or a shape — with its item range, the
/// baseline it stands on, and where it stands on the line when it belongs to one.
#[derive(Clone, Debug)]
pub(crate) struct Inline {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) baseline: f64,
    pub(crate) place: Option<InlinePlace>,
}

/// The Word arm's state for a page, shared with the pages a box builds.
pub(crate) struct WordPage {
    /// The items each inline item of a line placed, with the baseline it stands on: a page count
    /// that widens its line moves everything the item drew with the text beside it.
    inlines: Vec<Inline>,
    /// How a line's runs move when one of its page counts grows: the shift coefficients for runs
    /// before the field, the field itself and the runs after it.
    restates: BTreeMap<LineId, RestateShift>,
    /// The next visual-line id a flow drawing on this page may take. Shared with the pages a box
    /// builds, so lines in a table cell, header, footer or text box never collide with the body's.
    line_ids: std::rc::Rc<std::cell::Cell<LineId>>,
}

impl Default for WordPage {
    fn default() -> Self {
        Self {
            inlines: Vec::new(),
            restates: BTreeMap::new(),
            line_ids: Rc::new(std::cell::Cell::new(LineId::FIRST)),
        }
    }
}

impl WordPage {
    /// Fold another line's word state into this one.
    pub(crate) fn merge(&mut self, other: Self) {
        self.restates.extend(other.restates);
        self.inlines.extend(other.inlines);
        if other.line_ids.get() > self.line_ids.get() {
            self.line_ids.set(other.line_ids.get());
        }
    }

    /// Move every inline item's recorded range by `by`, after `by` items are inserted before it.
    pub(crate) fn shift_inlines(&mut self, by: usize) {
        if by == 0 {
            return;
        }
        for inline in &mut self.inlines {
            inline.range.start = inline.range.start.saturating_add(by);
            inline.range.end = inline.range.end.saturating_add(by);
        }
    }

    /// Rebase every inline range on a chunk starting at item index `offset`.
    pub(crate) fn rebase_inlines(&mut self, offset: usize) {
        if offset == 0 {
            return;
        }
        for inline in &mut self.inlines {
            inline.range.start = inline.range.start.saturating_sub(offset);
            inline.range.end = inline
                .range
                .end
                .saturating_sub(offset)
                .max(inline.range.start);
        }
    }
}

/// A page count the body states and the settling pass fills in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Count {
    Pages,
    SectionPages,
    Page,
}

/// What the Word arm records about a run's visual line, page-count restatement and flow.
#[derive(Clone, Debug, Default)]
pub(crate) struct WordText {
    /// Which visual line the run belongs to, so two lines on one baseline in different columns stay
    /// distinct.
    pub(crate) line_id: Option<LineId>,
    /// Which line's page-count restatement moves this run: a table row's cells share `line_id` for
    /// reading order but keep their own cell line so one cell's field does not move the next.
    pub(crate) restate_id: Option<LineId>,
    /// How many inter-word spaces precede the run, which a justified line restates over.
    pub(crate) restate_spaces: usize,
    /// The run's logical place on its line: what a restatement compares to know whether it stands
    /// before, at or after the field that grew.
    pub(crate) restate_order: Option<u32>,
    /// Which flow the run belongs to, ordering a page's header, body, notes and footer lines.
    pub(crate) flow: Flow,
    /// The page count this run stands for, filled in when the document's pages are known.
    pub(crate) count: Option<Count>,
    /// Whether the run ends with a hyphen inserted at a soft-hyphen line break.
    pub(crate) soft_break: bool,
    /// Whether the run stands on a left-aligned line, the only line a column-width reflow may
    /// continue from a partially drawn prefix.
    pub(crate) left_aligned: bool,
    /// Whether the run's line is tabbed or carries a list marker, whose remainder a column-width
    /// reflow names rather than re-anchoring it to the cell's left edge.
    pub(crate) tabbed: bool,
}

/// A decoration rule's span on its line, enough to move and widen it when a count grows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RuleRestate {
    /// The line whose restatement moves the rule.
    pub(crate) id: LineId,
    /// The logical order of the first and last runs the decoration spans.
    pub(crate) start_order: Option<u32>,
    pub(crate) end_order: Option<u32>,
    /// The inter-word spaces before the first and last run.
    pub(crate) start_spaces: usize,
    pub(crate) end_spaces: usize,
    /// The x range the decoration is clipped to, when its runs are clipped.
    pub(crate) clip: Option<(f64, f64)>,
    /// The dash and gap of a dotted or dashed decoration whose rule stands in at zero width for a
    /// page-count field: the dashes are laid out once the field's width is known.
    pub(crate) dash: Option<(f64, f64)>,
}

impl Text {
    /// The Word arm's bookkeeping for this run, creating it when the arm first records one.
    pub(crate) fn word_mut(&mut self) -> &mut WordText {
        self.word.get_or_insert_with(WordText::default)
    }
}

impl Page {
    /// A fresh page that continues this page's visual-line numbering, so a line allocated before a
    /// page turn keeps its place before the lines the next page draws.
    pub(crate) fn continuing_line_ids(&self, width_pt: f64, height_pt: f64) -> Self {
        let mut page = Self::new(width_pt, height_pt);
        if let Some(word) = &self.word {
            page.word = Some(WordPage {
                line_ids: std::rc::Rc::clone(&word.line_ids),
                ..WordPage::default()
            });
        }
        page.budget.measuring = self.budget.measuring;
        page
    }

    /// Give the page the Word arm's state, so every box built from it shares one line-id counter.
    pub(crate) fn ensure_word(&mut self) -> &mut WordPage {
        self.word.get_or_insert_with(WordPage::default)
    }

    /// A fresh visual-line id, unique on this page and every box carried onto it.
    pub(crate) fn next_line_id(&mut self) -> LineId {
        let word = self.ensure_word();
        let id = word.line_ids.get();
        word.line_ids.set(id.next());
        id
    }

    /// Record how a line's runs move when one of its page counts grows.
    pub(crate) fn restate_line(&mut self, line_id: LineId, layout: RestateLayout) {
        self.ensure_word().restates.insert(line_id, layout.shift());
    }

    /// Note that the items from `first` to the page's end are one inline item standing on
    /// `baseline`; a page without Word state records nothing.
    pub(crate) fn inline(&mut self, first: usize, baseline: f64) -> usize {
        let end = self.items.len();
        let Some(word) = self.word.as_mut() else {
            return 0;
        };
        let at = word.inlines.len();
        word.inlines.push(Inline {
            range: first..end,
            baseline,
            place: None,
        });
        at
    }

    /// Attach the inline item at `at` to `line_id`, with its logical place and spaces before it.
    pub(crate) fn inline_line(
        &mut self,
        at: usize,
        line_id: LineId,
        order: Option<u32>,
        spaces: usize,
    ) {
        if let Some(inline) = self.word.as_mut().and_then(|word| word.inlines.get_mut(at)) {
            inline.place = Some(InlinePlace {
                line: line_id,
                order,
                spaces,
            });
        }
    }

    /// Move every inline item's recorded range at or after `at` by `by`, after `by` items are
    /// inserted there.
    pub(crate) fn shift_inlines(&mut self, at: usize, by: usize) {
        if by == 0 {
            return;
        }
        if let Some(word) = &mut self.word {
            for inline in &mut word.inlines {
                if inline.range.start >= at {
                    inline.range.start += by;
                    inline.range.end += by;
                }
            }
        }
    }

    /// Take the inline item ranges a flow recorded, so they can be carried to the page the flow's
    /// items are pushed onto at the offset they actually land at.
    pub(crate) fn take_inlines(&mut self) -> Vec<Inline> {
        self.word
            .as_mut()
            .map_or_else(Vec::new, |word| std::mem::take(&mut word.inlines))
    }

    /// Record inline items whose ranges are relative to `offset`, clamped to the page's items.
    pub(crate) fn add_inlines(&mut self, inlines: Vec<Inline>, offset: usize) {
        if inlines.is_empty() {
            return;
        }
        let len = self.items.len();
        let word = self.ensure_word();
        for inline in inlines {
            let start = inline.range.start.saturating_add(offset);
            let end = inline.range.end.saturating_add(offset).min(len);
            if start < end {
                word.inlines.push(Inline {
                    range: start..end,
                    ..inline
                });
            }
        }
    }

    /// Drop inline item ranges that no item holds and trim the rest to the page's items.
    pub(crate) fn clamp_inlines(&mut self) {
        let len = self.items.len();
        if let Some(word) = &mut self.word {
            word.inlines.retain_mut(|inline| {
                inline.range.start = inline.range.start.min(len);
                inline.range.end = inline.range.end.min(len);
                inline.range.start < inline.range.end
            });
        }
    }

    /// Move inline item ranges to the items a cell trim kept, dropping ranges whose items all
    /// went.
    pub(crate) fn remap_inlines(&mut self, mapping: &[Option<usize>]) {
        let Some(word) = &mut self.word else {
            return;
        };
        word.inlines.retain_mut(|inline| {
            let mut kept: Option<(usize, usize)> = None;
            for old in inline.range.clone() {
                if let Some(new) = mapping.get(old).copied().flatten() {
                    kept = Some(match kept {
                        Some((start, _)) => (start, new + 1),
                        None => (new, new + 1),
                    });
                }
            }
            match kept {
                Some((start, end)) => {
                    inline.range = start..end;
                    true
                }
                None => false,
            }
        });
    }

    /// A page for a box of text whose runs are carried onto `parent`, sharing its face-choice bound.
    pub(crate) fn within(parent: &Page, width: f64, height: f64) -> Page {
        let mut page = Page::new(width, height);
        if let Some(word) = &parent.word {
            page.word = Some(WordPage {
                line_ids: std::rc::Rc::clone(&word.line_ids),
                ..WordPage::default()
            });
        }
        page.budget = FaceBudget {
            choice: std::rc::Rc::clone(&parent.budget.choice),
            measuring: parent.budget.measuring,
            #[cfg(test)]
            measures: std::rc::Rc::clone(&parent.budget.measures),
        };
        page
    }

    /// Replace the text at `at` and shape it again: a page count placed empty is restated once its
    /// text is known, moving the line's runs by the growth it states for the line's alignment and
    /// direction.
    pub(crate) fn restate(&mut self, faces: &Faces, at: usize, characters: String) {
        let mut grew = None;
        let mut answered = (Vec::new(), Vec::new());
        if let Some(Item::Text(text)) = self.items.get_mut(at) {
            let before = text.width();
            let field_span = (text.geometry.x_pt, text.geometry.x_pt + before);
            text.text = characters;
            text.shape = None;
            Self::spending(&self.budget.choice, self.budget.measuring, |work| {
                shape(faces, text, work);
            });
            if let Some(word) = &mut text.word {
                word.count = None;
            }
            let restate_id = text
                .word
                .as_ref()
                .and_then(|word| word.restate_id.or(word.line_id));
            let shift = restate_id
                .and_then(|id| {
                    self.word
                        .as_mut()
                        .and_then(|word| word.restates.remove(&id))
                })
                .unwrap_or_else(|| {
                    RestateLayout::new(RestateAlign::Left, text.style.direction, 0.0, 0.0, 0.0, 0)
                        .shift()
                });
            grew = Some((
                text.width() - before,
                text.geometry.baseline_pt,
                restate_id,
                text.word.as_ref().and_then(|word| word.restate_order),
                field_span,
                shift,
            ));
            answered = noted(text.drawn(), &self.faces.events);
        }
        self.note_drawn(faces, answered.0, answered.1);
        if let Some((grew, baseline_pt, line_id, field_order, field_span, mut shift)) = grew {
            self.shift_line(
                at,
                baseline_pt,
                line_id,
                field_order,
                grew,
                field_span,
                &mut shift,
            );
            if let Some(line_id) = line_id {
                self.ensure_word().restates.insert(line_id, shift);
            }
        }
    }

    /// Move the field at `at` and its line's other items by `grew`: a fixed line keeps its edge by
    /// alignment, a justified one sheds it from its spaces, and inline items and rules follow.
    #[expect(
        clippy::too_many_lines,
        clippy::too_many_arguments,
        reason = "one field's growth moved through a fixed or justified line's runs and rules"
    )]
    fn shift_line(
        &mut self,
        at: usize,
        baseline_pt: f64,
        line_id: Option<LineId>,
        field_order: Option<u32>,
        grew: f64,
        field_span: (f64, f64),
        shift: &mut RestateShift,
    ) {
        if grew == 0.0 {
            return;
        }
        let inlines: Vec<(std::ops::Range<usize>, Option<u32>, usize)> = self
            .word
            .as_ref()
            .into_iter()
            .flat_map(|word| word.inlines.iter())
            .filter(|inline| match (line_id, inline.place.as_ref()) {
                (Some(line_id), Some(place)) => place.line == line_id,
                (None, None) => (inline.baseline - baseline_pt).abs() <= FIT,
                _ => false,
            })
            .map(|inline| {
                let place = inline.place.as_ref();
                (
                    inline.range.clone(),
                    place.and_then(|place| place.order),
                    place.map_or(0, |place| place.spaces),
                )
            })
            .collect();
        let on_line = |index: usize, item: &Item| {
            inlines.iter().any(|(range, _, _)| range.contains(&index))
                || match item {
                    Item::Text(text) => {
                        let id = text
                            .word
                            .as_ref()
                            .and_then(|word| word.restate_id.or(word.line_id));
                        match (line_id, id) {
                            (Some(line_id), Some(id)) => id == line_id,
                            (None, None) => (text.geometry.baseline_pt - baseline_pt).abs() <= FIT,
                            _ => false,
                        }
                    }
                    _ => false,
                }
        };
        let belongs = |index: usize, item: &Item| -> bool {
            on_line(index, item)
                || matches!(item, Item::Rule(rule)
                    if rule.restate.is_some_and(|meta| Some(meta.id) == line_id))
        };
        // A kept field's decorations may stand after another kept field, so a line with an id is
        // gathered across the page; a line without one is identified by its baseline, whose runs
        // are contiguous.
        let members: Vec<usize> = if line_id.is_some() {
            (0..self.items.len())
                .filter(|&index| belongs(index, &self.items[index]))
                .collect()
        } else {
            let mut first = at;
            while first > 0 && belongs(first - 1, &self.items[first - 1]) {
                first -= 1;
            }
            let mut last = at + 1;
            while last < self.items.len() && belongs(last, &self.items[last]) {
                last += 1;
            }
            (first..last).collect()
        };
        let inline_of = |index: usize| -> Option<(Option<u32>, usize)> {
            inlines
                .iter()
                .find(|(range, _, _)| range.contains(&index))
                .map(|(_, order, spaces)| (*order, *spaces))
        };
        let order_of = |index: usize, item: &Item| -> Option<u32> {
            if let Some((order, _)) = inline_of(index) {
                return order;
            }
            match item {
                Item::Text(text) => text.word.as_ref().and_then(|word| word.restate_order),
                _ => None,
            }
        };
        let role_of_order = |order: Option<u32>| -> Option<Role> {
            let (Some(field_order), Some(order)) = (field_order, order) else {
                return None;
            };
            Some(match order.cmp(&field_order) {
                std::cmp::Ordering::Less => Role::Before,
                std::cmp::Ordering::Equal => Role::Field,
                std::cmp::Ordering::Greater => Role::After,
            })
        };
        let role_of = |order: Option<u32>, index: usize| -> Role {
            role_of_order(order).unwrap_or(match index.cmp(&at) {
                std::cmp::Ordering::Less => Role::Before,
                std::cmp::Ordering::Equal => Role::Field,
                std::cmp::Ordering::Greater => Role::After,
            })
        };
        let (field_left, field_right) = field_span;
        let geometric_roles = |left: f64, right: f64, rtl: bool| -> (Role, Role) {
            if right <= field_left + FIT {
                if rtl {
                    (Role::After, Role::After)
                } else {
                    (Role::Before, Role::Before)
                }
            } else if left >= field_right - FIT {
                if rtl {
                    (Role::Before, Role::Before)
                } else {
                    (Role::After, Role::After)
                }
            } else {
                (Role::Before, Role::After)
            }
        };
        let rule_roles = |rule: &Rule, meta: &RuleRestate, rtl: bool| -> (Role, Role) {
            if let (Some(start), Some(end)) = (
                role_of_order(meta.start_order),
                role_of_order(meta.end_order),
            ) {
                (start, end)
            } else {
                geometric_roles(rule.x_pt, rule.x_pt + rule.width_pt, rtl)
            }
        };
        let clipped_rule = |left: f64, right: f64, clip: Option<(f64, f64)>| -> (f64, f64) {
            let (left, right) = (left.min(right), left.max(right));
            let (left, right) = match clip {
                Some((from, to)) => (left.max(from), right.min(to)),
                None => (left, right),
            };
            if right < left {
                (left, left)
            } else {
                (left, right)
            }
        };
        let rtl_shift = match *shift {
            RestateShift::Fixed { rtl, .. } => rtl,
            RestateShift::Justified { direction, .. } => direction == Direction::Rtl,
        };
        match *shift {
            RestateShift::Fixed {
                before,
                field,
                following,
                rtl,
            } => {
                let coefficient = |role: Role| match role {
                    Role::Before => before,
                    Role::Field => field,
                    Role::After => following,
                };
                let start_edge = |role: Role| {
                    if rtl {
                        if role == Role::After {
                            following
                        } else {
                            before
                        }
                    } else {
                        coefficient(role)
                    }
                };
                let end_edge = |role: Role| {
                    if role == Role::Before {
                        before
                    } else {
                        following
                    }
                };
                for &index in &members {
                    let item = &mut self.items[index];
                    if index == at {
                        translate(item, field * grew, 0.0);
                        continue;
                    }
                    if let Item::Rule(rule) = item
                        && let Some(meta) = rule.restate
                        && Some(meta.id) == line_id
                    {
                        let (start_role, end_role) = rule_roles(rule, &meta, rtl);
                        let start_coeff = start_edge(start_role);
                        let end_coeff = end_edge(end_role);
                        let (left, right) = if rtl {
                            (
                                rule.x_pt + end_coeff * grew,
                                rule.x_pt + rule.width_pt + start_coeff * grew,
                            )
                        } else {
                            (
                                rule.x_pt + start_coeff * grew,
                                rule.x_pt + rule.width_pt + end_coeff * grew,
                            )
                        };
                        let (left, right) = clipped_rule(left, right, meta.clip);
                        rule.x_pt = left;
                        rule.width_pt = right - left;
                        continue;
                    }
                    if !on_line(index, item) {
                        continue;
                    }
                    let order = order_of(index, item);
                    let step = coefficient(role_of(order, index)) * grew;
                    if step != 0.0 {
                        translate(item, step, 0.0);
                    }
                }
            }
            RestateShift::Justified {
                left,
                right,
                slack,
                total_spaces,
                direction,
                space_room,
            } => {
                let old_slack = slack;
                let rtl = direction == Direction::Rtl;
                let new_slack = (old_slack - grew).max(-space_room);
                // What the line's spaces cannot absorb is shed from the field and the runs after
                // it, only as far as the field's own edge has room before the column's start edge:
                // a field that stands first has none, and the line overflows its end instead of
                // its start.
                let excess = (grew - old_slack - space_room).max(0.0);
                let total = spaces_f64(total_spaces);
                let field_room = match self.items.get(at) {
                    Some(Item::Text(text)) => {
                        let width = text.width();
                        let old_width = (width - grew).max(0.0);
                        let spaces = text.word.as_ref().map_or(0, |word| word.restate_spaces);
                        let share = if total > 0.0 {
                            spaces_f64(spaces) / total
                        } else {
                            0.0
                        };
                        let x = text.geometry.x_pt;
                        let base = if rtl {
                            left + right - x - share * old_slack - old_width
                        } else {
                            x - share * old_slack
                        };
                        (base + share * new_slack - left).max(0.0)
                    }
                    _ => 0.0,
                };
                let excess_shift = if rtl {
                    excess.min(field_room)
                } else {
                    -excess.min(field_room)
                };
                for &index in &members {
                    let item = &mut self.items[index];
                    if let Item::Rule(rule) = item
                        && let Some(meta) = rule.restate
                        && Some(meta.id) == line_id
                    {
                        let share_start = if total > 0.0 {
                            spaces_f64(meta.start_spaces) / total
                        } else {
                            0.0
                        };
                        let share_end = if total > 0.0 {
                            spaces_f64(meta.end_spaces) / total
                        } else {
                            0.0
                        };
                        let (left_old, right_old) = (rule.x_pt, rule.x_pt + rule.width_pt);
                        let (base_start, base_end) = if rtl {
                            (
                                left + right - right_old - share_start * old_slack,
                                left + right - left_old - share_end * old_slack,
                            )
                        } else {
                            (
                                left_old - share_start * old_slack,
                                right_old - share_end * old_slack,
                            )
                        };
                        let (start_role, end_role) = rule_roles(rule, &meta, rtl);
                        let after_start = start_role == Role::After;
                        let after_end = end_role != Role::Before;
                        let new_base_start = base_start + if after_start { grew } else { 0.0 };
                        let new_base_end = base_end + if after_end { grew } else { 0.0 };
                        let (new_left, new_right) = if rtl {
                            (
                                left + right - (new_base_end + share_end * new_slack),
                                left + right - (new_base_start + share_start * new_slack),
                            )
                        } else {
                            (
                                new_base_start + share_start * new_slack,
                                new_base_end + share_end * new_slack,
                            )
                        };
                        let shift = |role: Role| {
                            if role == Role::Before {
                                0.0
                            } else {
                                excess_shift
                            }
                        };
                        let (new_left, new_right) = if rtl {
                            (new_left + shift(end_role), new_right + shift(start_role))
                        } else {
                            (new_left + shift(start_role), new_right + shift(end_role))
                        };
                        let (new_left, new_right) = clipped_rule(new_left, new_right, meta.clip);
                        rule.x_pt = new_left;
                        rule.width_pt = new_right - new_left;
                        continue;
                    }
                    if !on_line(index, item) {
                        continue;
                    }
                    // An equation, picture or shape on the line is not a text run of its own: it
                    // moves with the spaces before it, not with the run's own place.
                    if let Some((order, spaces)) = inline_of(index) {
                        let following = match (field_order, order) {
                            (Some(field_order), Some(order)) => order > field_order,
                            _ => index > at,
                        };
                        let share = if total > 0.0 {
                            spaces_f64(spaces) / total
                        } else {
                            0.0
                        };
                        let mut delta = if rtl {
                            -share * (new_slack - old_slack)
                        } else {
                            share * (new_slack - old_slack)
                        };
                        if following {
                            delta += if rtl { -grew } else { grew } + excess_shift;
                        }
                        if delta != 0.0 {
                            translate(item, delta, 0.0);
                        }
                        continue;
                    }
                    let Item::Text(text) = item else {
                        continue;
                    };
                    let following = match (
                        field_order,
                        text.word.as_ref().and_then(|word| word.restate_order),
                    ) {
                        (Some(field_order), Some(order)) => order > field_order,
                        _ => index > at,
                    };
                    let width = text.width();
                    let old_width = if index == at {
                        (width - grew).max(0.0)
                    } else {
                        width
                    };
                    let spaces = text.word.as_ref().map_or(0, |word| word.restate_spaces);
                    let share = if total > 0.0 {
                        spaces_f64(spaces) / total
                    } else {
                        0.0
                    };
                    let old_x = text.geometry.x_pt;
                    let old_base = if rtl {
                        left + right - old_x - share * old_slack - old_width
                    } else {
                        old_x - share * old_slack
                    };
                    let base = if following { old_base + grew } else { old_base };
                    let new_x = if rtl {
                        left + right - (base + share * new_slack + width)
                    } else {
                        base + share * new_slack
                    };
                    let new_x = if following || index == at {
                        new_x + excess_shift
                    } else {
                        new_x
                    };
                    let delta = new_x - old_x;
                    if delta != 0.0 {
                        translate(item, delta, 0.0);
                    }
                }
                if let RestateShift::Justified { slack: current, .. } = shift {
                    *current = new_slack;
                }
            }
        }
        self.expand_dashes(line_id, rtl_shift);
    }

    /// Lay out the dashes of a dotted or dashed decoration whose rule stood in at zero width for a
    /// page-count field, counting dashes past the item bound as dropped.
    fn expand_dashes(&mut self, line_id: Option<LineId>, rtl: bool) {
        let mut expansions: Vec<(usize, Rule)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| match item {
                Item::Rule(rule)
                    if rule.width_pt > FIT
                        && rule.restate.is_some_and(|meta| {
                            Some(meta.id) == line_id && meta.dash.is_some()
                        }) =>
                {
                    Some((index, rule.clone()))
                }
                _ => None,
            })
            .collect();
        expansions.reverse();
        let limit = vocabulary().render.items_max_per_page;
        for (index, rule) in expansions {
            let Some(meta) = rule.restate else {
                continue;
            };
            let Some((dash, gap)) = meta.dash else {
                continue;
            };
            let Some((left, right)) = clipped(rule.x_pt, rule.width_pt, meta.clip) else {
                continue;
            };
            let span = right - left;
            let room = limit.saturating_sub(self.items.len().saturating_sub(1));
            let mut rules = Vec::new();
            let mut dropped = 0_usize;
            for (x, end) in dash_spans(left, right, dash, gap) {
                if rules.len() >= room {
                    dropped += 1;
                    continue;
                }
                let share = share_across(
                    meta.start_spaces,
                    meta.end_spaces,
                    left,
                    span,
                    x,
                    end - x,
                    rtl,
                );
                rules.push(Item::Rule(Rule {
                    x_pt: x,
                    width_pt: end - x,
                    restate: Some(RuleRestate {
                        start_spaces: share,
                        end_spaces: share,
                        dash: None,
                        ..meta
                    }),
                    ..rule.clone()
                }));
            }
            self.report.dropped = self.report.dropped.saturating_add(dropped);
            let added = rules.len().cast_signed() - 1;
            self.items.splice(index..=index, rules);
            if added != 0
                && let Some(word) = &mut self.word
            {
                for inline in &mut word.inlines {
                    if inline.range.start > index {
                        inline.range.start = inline.range.start.saturating_add_signed(added);
                    }
                    if inline.range.end > index {
                        inline.range.end = inline.range.end.saturating_add_signed(added);
                    }
                }
            }
        }
    }

    /// Share another page's face-choice bound and measurement state, for a scratch page that lays
    /// text carried onto that page.
    pub(crate) fn share_budget(&mut self, other: &Page) {
        self.budget.choice = Rc::clone(&other.budget.choice);
        self.budget.measuring = other.budget.measuring;
        #[cfg(test)]
        {
            self.budget.measures = Rc::clone(&other.budget.measures);
        }
    }

    /// Take the Word state a flow left off its lines, keeping the page's line-id counter shared so
    /// lines laid later continue past it.
    pub(crate) fn take_word_leftover(&mut self) -> Option<WordPage> {
        let word = self.word.as_mut()?;
        Some(WordPage {
            inlines: std::mem::take(&mut word.inlines),
            restates: std::mem::take(&mut word.restates),
            line_ids: std::rc::Rc::clone(&word.line_ids),
        })
    }

    /// Take the Word state of the lines `line_ids` and the original item indices `originals`, with
    /// inline ranges rebased to the line's own items.
    pub(crate) fn take_word_for(
        &mut self,
        line_ids: &BTreeSet<LineId>,
        originals: &[usize],
    ) -> Option<WordPage> {
        let word = self.word.as_mut()?;
        let restates: BTreeMap<LineId, RestateShift> = line_ids
            .iter()
            .filter_map(|id| word.restates.remove(id).map(|shift| (*id, shift)))
            .collect();
        let mut inlines = Vec::new();
        let mut kept = Vec::new();
        for inline in std::mem::take(&mut word.inlines) {
            let Some(&first) = originals.first() else {
                kept.push(inline);
                continue;
            };
            let last = originals.last().copied().unwrap_or(first);
            if inline.range.end <= first {
                continue;
            }
            if inline.range.start > last {
                kept.push(inline);
                continue;
            }
            let Some(start) = originals
                .iter()
                .position(|&o| o >= inline.range.start && o < inline.range.end)
            else {
                continue;
            };
            let end = originals
                .iter()
                .rposition(|&o| o >= inline.range.start && o < inline.range.end)
                .map_or(start + 1, |at| at + 1);
            if inline.range.end > last.saturating_add(1) {
                kept.push(inline.clone());
            }
            inlines.push(Inline {
                range: start..end,
                ..inline
            });
        }
        word.inlines = kept;
        if restates.is_empty() && inlines.is_empty() {
            return None;
        }
        Some(WordPage {
            inlines,
            restates,
            line_ids: Rc::clone(&word.line_ids),
        })
    }

    /// Fold another page's report and faces into this one: a box's own page draws into this page
    /// and its findings belong to it. Every per-page count is merged, the runs the arm already
    /// named outside included, so the finishing pass does not name them twice; the missing-glyph
    /// box count is counted once the page is drawn and is not merged.
    pub(crate) fn absorb(&mut self, faces: &Faces, other: Self) {
        self.absorb_at(faces, other, 0);
    }

    /// Fold another page's Word state into this one, with its inline ranges moved by `offset`.
    pub(crate) fn absorb_word_at(&mut self, other: Option<WordPage>, offset: usize) {
        let Some(other_word) = other else {
            return;
        };
        let inherited = Rc::clone(&other_word.line_ids);
        let word = match self.word.as_mut() {
            Some(word) => {
                if inherited.get() > word.line_ids.get() {
                    word.line_ids.set(inherited.get());
                }
                word
            }
            None => self.word.insert(WordPage {
                line_ids: inherited,
                ..WordPage::default()
            }),
        };
        word.restates.extend(other_word.restates);
        for inline in other_word.inlines {
            word.inlines.push(Inline {
                range: inline.range.start.saturating_add(offset)
                    ..inline.range.end.saturating_add(offset),
                ..inline
            });
        }
        self.clamp_inlines();
    }

    /// Fold another page's report and faces into this one, with its inline ranges moved by `offset`.
    pub(crate) fn absorb_at(&mut self, faces: &Faces, mut other: Self, offset: usize) {
        let report = std::mem::take(&mut other.report);
        let other_faces = std::mem::take(&mut other.faces);
        self.absorb_report_at(
            faces,
            PageSlice {
                report,
                faces: other_faces,
            },
        );
        self.absorb_word_at(other.word, offset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::order::Direction;
    use crate::font::set::Faces;
    use crate::render::page::fixtures::{line, run};
    use crate::render::page::{BLACK, Item, Page, Rule, highlight};
    use crate::writing::page::FIT;

    #[test]
    fn a_dotted_count_underline_cut_by_the_item_bound_counts_its_dashes_as_dropped() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            line(1),
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut count = run("", None, Direction::Ltr);
        count.word_mut().line_id = Some(line(1));
        count.word_mut().restate_id = Some(line(1));
        count.word_mut().restate_order = Some(1);
        count.geometry.x_pt = 100.0;
        count.word_mut().count = Some(Count::Pages);
        page.push_text(faces, count);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.geometry.baseline_pt,
            _ => panic!("the count"),
        };
        page.push(Item::Rule(Rule {
            x_pt: 100.0,
            y_pt: baseline + 1.0,
            width_pt: 0.0,
            height_pt: 0.6,
            colour: [0.0, 0.0, 0.0],
            transform: None,
            restate: Some(RuleRestate {
                id: line(1),
                start_order: Some(1),
                end_order: Some(1),
                start_spaces: 0,
                end_spaces: 0,
                clip: None,
                dash: Some((0.8, 0.8)),
            }),
        }));
        let bound = vocabulary().render.items_max_per_page;
        while page.items.len() < bound {
            page.push(Item::Rule(Rule {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                height_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
                transform: None,
                restate: None,
            }));
        }
        page.restate(faces, 0, "1".to_string());
        assert_eq!(page.items.len(), bound, "the page keeps its item bound");
        assert!(
            page.report.dropped > 0,
            "the dashes the item bound cut are counted as dropped"
        );
    }

    #[test]
    fn a_count_filled_in_after_its_line_moves_what_follows_it() {
        // A page-count field is placed empty, because no pass knows the count while the page is being
        // built, and filled in once the pages are settled. What follows it on the line was placed
        // against the empty width, so it moves by the count's own width — and a line drawn right to
        // left grows to the left, so the count's own left edge moves with it.
        let faces = Faces::carried();
        for direction in [Direction::Ltr, Direction::Rtl] {
            let mut page = Page::new(600.0, 800.0);
            page.push_text(faces, run("", None, direction));
            page.push_text(faces, run("after", None, direction));
            let Item::Text(before) = &page.items[1] else {
                panic!("the page holds two runs");
            };
            let before = before.geometry.x_pt;
            page.restate(faces, 0, "12".to_string());
            let (Item::Text(count), Item::Text(after)) = (&page.items[0], &page.items[1]) else {
                panic!("the page holds two runs");
            };
            let grew = count.shape.as_ref().expect("the count is shaped").width_pt;
            assert!(grew > 0.0, "the count is wider than nothing");
            let moved = after.geometry.x_pt - before;
            let expected = if direction == Direction::Rtl {
                -grew
            } else {
                grew
            };
            assert!(
                (moved - expected).abs() < 1e-9,
                "{direction:?}: the run after the count moved by {moved}, not {expected}"
            );
        }
    }

    #[test]
    fn a_zero_width_decoration_placeholder_outside_its_clip_is_not_created() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            line(1),
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut count = run("", None, Direction::Ltr);
        count.word_mut().line_id = Some(line(1));
        count.word_mut().restate_id = Some(line(1));
        count.word_mut().restate_order = Some(2);
        count.geometry.x_pt = 100.0;
        page.push_text(faces, count);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.geometry.baseline_pt,
            _ => panic!("the count"),
        };
        let before = page.items.len();
        highlight(
            &mut page,
            100.0,
            0.0,
            baseline,
            10.0,
            [1.0, 1.0, 0.0],
            Some((200.0, 300.0)),
            true,
        );
        assert_eq!(
            page.items.len(),
            before,
            "a field outside its clip draws no placeholder"
        );
        highlight(
            &mut page,
            100.0,
            0.0,
            baseline,
            10.0,
            [1.0, 1.0, 0.0],
            Some((50.0, 105.0)),
            true,
        );
        let Item::Rule(rule) = page.items.last_mut().expect("the placeholder") else {
            panic!("the highlight");
        };
        rule.restate = Some(RuleRestate {
            id: line(1),
            start_order: Some(2),
            end_order: Some(2),
            start_spaces: 0,
            end_spaces: 0,
            clip: Some((50.0, 105.0)),
            dash: None,
        });
        page.restate(faces, 0, "12".to_string());
        let Item::Rule(rule) = page.items.last().expect("the grown highlight") else {
            panic!("the highlight");
        };
        assert!(rule.width_pt > 0.0, "the highlight grows over the count");
        assert!(
            rule.x_pt + rule.width_pt <= 105.0 + FIT,
            "the grown highlight stays inside its clip: {}",
            rule.x_pt + rule.width_pt
        );
    }

    #[test]
    fn a_count_on_a_right_aligned_or_centered_line_keeps_its_alignment() {
        let faces = Faces::carried();
        for (align, field_shift, following_shift) in [
            (RestateAlign::Right, -1.0, 0.0),
            (RestateAlign::Center, -0.5, 0.5),
        ] {
            let mut page = Page::new(600.0, 800.0);
            page.restate_line(
                line(1),
                RestateLayout::new(align, Direction::Ltr, 0.0, 600.0, 0.0, 0),
            );
            let mut count = run("", None, Direction::Ltr);
            count.word_mut().line_id = Some(line(1));
            count.word_mut().restate_id = Some(line(1));
            count.geometry.x_pt = 100.0;
            page.push_text(faces, count);
            let mut after = run("after", None, Direction::Ltr);
            after.word_mut().line_id = Some(line(1));
            after.word_mut().restate_id = Some(line(1));
            after.geometry.x_pt = 120.0;
            page.push_text(faces, after);
            page.restate(faces, 0, "12".to_string());
            let (Item::Text(count), Item::Text(after)) = (&page.items[0], &page.items[1]) else {
                panic!("the page holds the count and the run after it");
            };
            let grew = count.shape.as_ref().expect("the count is shaped").width_pt;
            assert!(
                (count.geometry.x_pt - (100.0 + field_shift * grew)).abs() < 1e-9,
                "the count moves by its alignment share: {} against {}",
                count.geometry.x_pt,
                100.0 + field_shift * grew
            );
            assert!(
                (after.geometry.x_pt - (120.0 + following_shift * grew)).abs() < 1e-9,
                "the run after it moves by its alignment share: {} against {}",
                after.geometry.x_pt,
                120.0 + following_shift * grew
            );
        }
    }

    #[test]
    fn a_count_after_an_equation_leaves_the_equation_before_it_in_place() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            line(1),
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut field = run("", None, Direction::Ltr);
        field.word_mut().line_id = Some(line(1));
        field.word_mut().restate_id = Some(line(1));
        field.word_mut().restate_order = Some(2);
        field.geometry.x_pt = 100.0;
        page.push_text(faces, field);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.geometry.baseline_pt,
            _ => panic!("the count"),
        };
        let first = page.items.len();
        let mut script = run("x", None, Direction::Ltr);
        script.geometry.baseline_pt = baseline;
        script.geometry.x_pt = 50.0;
        script.word_mut().line_id = Some(line(1));
        script.word_mut().restate_id = Some(line(1));
        script.word_mut().restate_order = Some(1);
        page.push_text(faces, script);
        let at = page.inline(first, baseline);
        page.inline_line(at, line(1), Some(1), 0);
        let mut after = run("after", None, Direction::Ltr);
        after.geometry.baseline_pt = baseline;
        after.geometry.x_pt = 150.0;
        after.word_mut().line_id = Some(line(1));
        after.word_mut().restate_id = Some(line(1));
        after.word_mut().restate_order = Some(3);
        page.push_text(faces, after);
        let equation_before = match &page.items[1] {
            Item::Text(text) => text.geometry.x_pt,
            _ => panic!("the equation"),
        };
        let after_before = match &page.items[2] {
            Item::Text(text) => text.geometry.x_pt,
            _ => panic!("the following run"),
        };
        page.restate(faces, 0, "12".to_string());
        let grew = match &page.items[0] {
            Item::Text(text) => text.shape.as_ref().expect("the count is shaped").width_pt,
            _ => panic!("the count"),
        };
        let equation_after = match &page.items[1] {
            Item::Text(text) => text.geometry.x_pt,
            _ => panic!("the equation"),
        };
        let after_after = match &page.items[2] {
            Item::Text(text) => text.geometry.x_pt,
            _ => panic!("the following run"),
        };
        assert!(
            (equation_after - equation_before).abs() < 1e-9,
            "the equation before the field stays in place: {equation_after} against {equation_before}"
        );
        assert!(
            (after_after - (after_before + grew)).abs() < 1e-9,
            "the run after the field moves by its width: {after_after} against {}",
            after_before + grew
        );
    }

    #[test]
    fn an_equation_range_clamped_at_the_item_bound_does_not_move_a_later_run() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            line(1),
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut field = run("", None, Direction::Ltr);
        field.word_mut().line_id = Some(line(1));
        field.word_mut().restate_id = Some(line(1));
        field.word_mut().restate_order = Some(1);
        field.geometry.x_pt = 10.0;
        page.push_text(faces, field);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.geometry.baseline_pt,
            _ => panic!("the count"),
        };
        page.push(Item::Rule(Rule {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 1.0,
            height_pt: 1.0,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        // A source page recorded an equation over items 0..1, carried at an offset past the items
        // this page holds at the time: the range must stop at the items actually carried.
        page.add_inlines(
            vec![Inline {
                range: 0..1,
                baseline,
                place: None,
            }],
            2,
        );
        page.inline_line(0, line(1), Some(2), 0);
        let mut unrelated = run("far", None, Direction::Ltr);
        unrelated.geometry.baseline_pt = baseline;
        unrelated.geometry.x_pt = 200.0;
        page.push_text(faces, unrelated);
        let before = match &page.items[2] {
            Item::Text(text) => text.geometry.x_pt,
            _ => panic!("the unrelated run"),
        };
        page.restate(faces, 0, "12".to_string());
        let after = match &page.items[2] {
            Item::Text(text) => text.geometry.x_pt,
            _ => panic!("the unrelated run"),
        };
        assert!(
            (after - before).abs() < 1e-9,
            "the unrelated run stays put: {after} against {before}"
        );
    }

    #[test]
    fn a_count_does_not_move_an_equation_on_another_line_at_its_baseline() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        let mut field_run = run("", None, Direction::Ltr);
        field_run.word_mut().line_id = Some(line(1));
        page.push_text(faces, field_run);
        let Item::Text(field) = &page.items[0] else {
            panic!("the page holds the count");
        };
        let baseline = field.geometry.baseline_pt;
        let mut other = run("", None, Direction::Ltr);
        other.word_mut().line_id = Some(line(9));
        page.push_text(faces, other);
        page.ensure_word();
        let first = page.items.len();
        let mut script = run("2", None, Direction::Ltr);
        script.geometry.baseline_pt = baseline - 4.0;
        page.push_text(faces, script);
        let at = page.inline(first, baseline);
        page.inline_line(at, line(9), None, 0);
        let Item::Text(other_before) = &page.items[1] else {
            panic!("the page holds the other line");
        };
        let other_before = other_before.geometry.x_pt;
        page.restate(faces, 0, "12".to_string());
        let Item::Text(other_after) = &page.items[1] else {
            panic!("the page holds the other line");
        };
        assert!(
            (other_after.geometry.x_pt - other_before).abs() < 1e-9,
            "the other line's equation stays put"
        );
    }

    #[test]
    fn a_count_on_a_right_to_left_line_keeps_its_own_alignment() {
        let faces = Faces::carried();
        for (align, before_shift, field_shift, following_shift) in [
            (RestateAlign::Right, 1.0, 0.0, 0.0),
            (RestateAlign::Center, 0.5, -0.5, -0.5),
        ] {
            let mut page = Page::new(600.0, 800.0);
            page.restate_line(
                line(1),
                RestateLayout::new(align, Direction::Rtl, 0.0, 600.0, 0.0, 0),
            );
            let mut before = run("before", None, Direction::Rtl);
            before.word_mut().line_id = Some(line(1));
            before.word_mut().restate_id = Some(line(1));
            before.geometry.x_pt = 80.0;
            page.push_text(faces, before);
            let mut count = run("", None, Direction::Rtl);
            count.word_mut().line_id = Some(line(1));
            count.word_mut().restate_id = Some(line(1));
            count.geometry.x_pt = 100.0;
            page.push_text(faces, count);
            let mut after = run("after", None, Direction::Rtl);
            after.word_mut().line_id = Some(line(1));
            after.word_mut().restate_id = Some(line(1));
            after.geometry.x_pt = 120.0;
            page.push_text(faces, after);
            page.restate(faces, 1, "12".to_string());
            let grew = match &page.items[1] {
                Item::Text(text) => text.shape.as_ref().expect("the count is shaped").width_pt,
                _ => panic!("the count"),
            };
            let x = |at: usize| match &page.items[at] {
                Item::Text(text) => text.geometry.x_pt,
                _ => panic!("text"),
            };
            assert!((x(0) - (80.0 + before_shift * grew)).abs() < 1e-9);
            assert!((x(1) - (100.0 + field_shift * grew)).abs() < 1e-9);
            assert!((x(2) - (120.0 + following_shift * grew)).abs() < 1e-9);
        }
    }

    #[test]
    fn a_page_folded_into_another_moves_the_equation_on_its_restated_line() {
        let faces = Faces::carried();
        let mut inner = Page::new(600.0, 800.0);
        inner.restate_line(
            line(1),
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut field = run("", None, Direction::Ltr);
        field.word_mut().line_id = Some(line(1));
        field.word_mut().restate_id = Some(line(1));
        field.geometry.x_pt = 0.0;
        inner.push_text(faces, field);
        let baseline = 100.0;
        let first = inner.items.len();
        inner.push(Item::Rule(Rule {
            x_pt: 10.0,
            y_pt: 20.0,
            width_pt: 5.0,
            height_pt: 0.5,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        let mut script = run("2", None, Direction::Ltr);
        script.geometry.baseline_pt = baseline - 4.0;
        inner.push_text(faces, script);
        let at = inner.inline(first, baseline);
        inner.inline_line(at, line(1), None, 0);

        let mut outer = Page::new(600.0, 800.0);
        outer.push(Item::Rule(Rule {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 1.0,
            height_pt: 1.0,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        let offset = outer.items.len();
        for item in std::mem::take(&mut inner.items) {
            outer.push(item);
        }
        outer.absorb_at(faces, inner, offset);
        outer.restate(faces, offset, "12".to_string());
        let grew = match &outer.items[offset] {
            Item::Text(text) => text.shape.as_ref().expect("the count is shaped").width_pt,
            _ => panic!("the count"),
        };
        let Item::Rule(rule) = &outer.items[offset + 1] else {
            panic!("the equation's rule");
        };
        assert!(
            (rule.x_pt - (10.0 + grew)).abs() < 1e-9,
            "the absorbed equation moves with its line: {} against {grew}",
            rule.x_pt - 10.0
        );
    }

    #[test]
    fn a_count_filled_in_moves_the_equation_standing_beside_it() {
        // An equation is one thing drawn in several items, and only some of them stand on the line's
        // baseline: a fraction's bar and its denominator do not, and neither does a superscript. Every
        // item the equation placed moves with the text beside it, so a count that widens the line
        // moves the whole equation rather than tearing it apart.
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.push_text(faces, run("", None, Direction::Ltr));
        let Item::Text(field) = &page.items[0] else {
            panic!("the page holds the count");
        };
        let baseline = field.geometry.baseline_pt;
        let first = page.items.len();
        page.push(Item::Rule(Rule {
            x_pt: 10.0,
            y_pt: 20.0,
            width_pt: 5.0,
            height_pt: 0.5,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        // A script, raised above the line's baseline: an item the equation placed that no baseline of
        // its own would find.
        let mut script = run("2", None, Direction::Ltr);
        script.geometry.baseline_pt = baseline - 4.0;
        page.push_text(faces, script);
        page.ensure_word();
        page.inline(first, baseline);
        page.restate(faces, 0, "12".to_string());
        let Item::Text(count) = &page.items[0] else {
            panic!("the page holds the count");
        };
        let grew = count.shape.as_ref().expect("the count is shaped").width_pt;
        let Item::Rule(rule) = &page.items[1] else {
            panic!("the page holds the rule");
        };
        assert!(
            (rule.x_pt - (10.0 + grew)).abs() < 1e-9,
            "the rule moved by the count's width: {} against {grew}",
            rule.x_pt - 10.0
        );
        let Item::Text(script) = &page.items[2] else {
            panic!("the page holds the script");
        };
        assert!(
            (script.geometry.x_pt - grew).abs() < 1e-9,
            "the script moved by the count's width: {} against {grew}",
            script.geometry.x_pt
        );
    }
    #[test]
    fn boxes_on_a_page_share_one_line_id_counter() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.ensure_word();
        let mut first = Page::within(&page, 600.0, 800.0);
        let mut second = Page::within(&page, 600.0, 800.0);
        let first_id = first.next_line_id();
        let second_id = second.next_line_id();
        assert_ne!(first_id, second_id);
        page.absorb_at(faces, first, 0);
        page.absorb_at(faces, second, 0);
        let next = page.next_line_id();
        assert_ne!(next, first_id);
        assert_ne!(next, second_id);
    }

    #[test]
    fn a_count_restated_moves_only_its_own_visual_line() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        let mut count = run("", None, Direction::Ltr);
        count.word_mut().line_id = Some(line(1));
        let mut after = run("after", None, Direction::Ltr);
        after.word_mut().line_id = Some(line(1));
        after.geometry.x_pt = 20.0;
        let mut other = run("other", None, Direction::Ltr);
        other.word_mut().line_id = Some(line(2));
        other.geometry.x_pt = 20.0;
        page.push_text(faces, count);
        page.push_text(faces, after);
        page.push_text(faces, other);
        page.restate(faces, 0, "12".to_string());
        let (Item::Text(count), Item::Text(after), Item::Text(other)) =
            (&page.items[0], &page.items[1], &page.items[2])
        else {
            panic!("the page holds three runs");
        };
        let grew = count.shape.as_ref().expect("the count is shaped").width_pt;
        assert!((after.geometry.x_pt - (20.0 + grew)).abs() < 0.01);
        assert!(
            (other.geometry.x_pt - 20.0).abs() < 0.001,
            "the other column stays put"
        );
    }
}
