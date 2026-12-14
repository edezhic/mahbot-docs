//! The order a page's text is delivered in: down one column and then the next, each draw once.
//!
//! A PDF usually states no reading order of its own: its content stream draws glyphs in whatever
//! order its producer chose, and the text pass delivers them in that order, so a two-column page
//! interleaves its columns and a converter that draws a line twice delivers it twice. This module
//! collects a page's characters with where the page shows them and replays them the way a person
//! reads the page.
//!
//! A page is reordered only where the evidence is unambiguous: a vertical gutter of whitespace with
//! prose on both sides of it, columns of comparable width, and no ruling line saying the page is
//! tabular. A page the evidence does not establish keeps the order it arrived in, which is the text
//! pass's own: every character the page shows is forwarded to the pass as it is drawn, so that order
//! is the pass's text rather than a replay of it. No page's content changes except where a draw
//! repeats another.
//!
//! - A gutter is a stretch of x no line of the columns has ink in, wide enough to be one, with prose
//!   on both sides. A column's ragged right edge is no gutter: where the longest of its lines ends is
//!   the gutter's left edge, so a row whose left-hand line stops short of the measure is still a row
//!   of two columns' lines rather than a line of the whole page.
//! - The columns must be of comparable width: a page whose sides are that unequal is a column of
//!   text beside a narrow one, and it keeps the order it arrived in rather than splitting the wide
//!   column's text between two orders.
//! - A line that runs the width of the text block as one stretch of text — a title, an abstract, a
//!   note — is no column's line: it neither closes a gutter nor widens the text beside one, so a
//!   page whose abstract or footnote runs over the gutter still reads column by column. A narrower
//!   line that crosses a gutter is neither a column's line nor a block line, so the page keeps the
//!   order it arrived in.
//! - A page that draws a ruling line across the gutter it would otherwise be reordered on — a row
//!   rule between two of its lines, or a column rule down the gutter — is tabular: a person reads
//!   its rows across, not its cells down. A table whose cells hold prose and which draws no ruling
//!   line cannot be told from two columns of prose, and is reordered. A ruling line is seen only
//!   where the text pass reports the path it is drawn with: the pass reports `S` and `F`/`f`, not
//!   `s`, `f*`, `B`, `B*` or `b`, so a table whose borders are drawn only with those operators, and
//!   never by a later `S` or `F`/`f`, may be read column-major.
//! - A full-width line above the columns is read first and one below them last; a full-width line
//!   between them separates two bands of columns. A page written right to left is read from its
//!   right-hand column. A page number, or a short note, standing above the text of every other
//!   column is read before them, and one standing below them after them: it is set apart from its
//!   own column's line spacing and narrower than `reading_order.prose_fill` of the column's widest
//!   line, so it is one of the page's own lines rather than the left column's last line or the right
//!   column's first. A heading or a paragraph that fills the column's measure stays where the column
//!   puts it, whether it stands between two of the column's lines or at their end.
//! - A draw — one shown string — that repeats an earlier draw at effectively the same place is
//!   delivered once, the first kept. A draw at another place stays where it is repeated, and
//!   different text drawn in the same place stays whole: that is overprinting, and both draws are
//!   content, every word of both. This is the one place where the content of the delivered text
//!   differs from the pass's.
//! - Suppression never changes whether a page is delivered as a picture: the floor that decides it
//!   is measured on what the page shows, duplicates included.
//! - A page whose document states its own reading order is reordered like any other: the structure
//!   tree's order is not consulted, and geometry is better than the content stream's order that
//!   stands in its place.
//! - A page whose text outgrows the buffer keeps the order it arrived in and every draw of it. The
//!   reconstruction holds a record of each of its characters — the glyph, the matrix it was drawn
//!   with, its advance and its size, 88 bytes — and a record for each word, 96 bytes. At the bound
//!   that is some six mebibytes of records for prose and some twelve for a page of one-character
//!   draws, the most the bound allows; the duplicate-draw index and the vectors' spare capacity can
//!   roughly double either at the peak, while the pass holds only the page's text.
//! - A page whose pass failed part-way is not reordered: it is delivered as a picture of itself
//!   anyway, and the partial text it produced is delivered as the pass gave it, every draw of it.
//! - Text the page does not show — a word at a coordinate outside its box — establishes no layout,
//!   so a page that states text off itself keeps the order it arrived in.
//! - A short line standing in the gutter's own x-range — a centred page number, a running head — is
//!   ink like any other, so it closes the gutter where it stands and the page may establish no
//!   layout at all: the sweep cannot tell such a line from a column's without the gutter it hides.
//!
//! The page's own turn is applied to the geometry, so its columns are judged in the orientation a
//! person sees it in — the one its picture is drawn in.

use super::{VisibleArea, crop_edge_slack};
use crate::font::order::Direction;
use hayro_current::hayro_syntax::page::Rotation;
use pdf_extract::{MediaBox, OutputDev, OutputError, Path, PathOp, PlainTextOutput, Transform};
use std::collections::HashMap;

/// Against `reading_order.duplicate_draw_pt`.
fn duplicate_draw_pt() -> f64 {
    crate::vocabulary::vocabulary()
        .reading_order
        .duplicate_draw_pt
}

/// Against `reading_order.min_lines_per_column`.
fn min_lines_per_column() -> usize {
    crate::vocabulary::vocabulary()
        .reading_order
        .min_lines_per_column
}

/// Against `reading_order.min_words_per_line`.
fn min_words_per_line() -> usize {
    crate::vocabulary::vocabulary()
        .reading_order
        .min_words_per_line
}

/// Against `reading_order.prose_fill`.
fn prose_fill() -> f64 {
    crate::vocabulary::vocabulary().reading_order.prose_fill
}

/// Against `reading_order.min_gutter_em`.
fn min_gutter_em() -> f64 {
    crate::vocabulary::vocabulary().reading_order.min_gutter_em
}

/// Against `reading_order.line_band_em`.
fn line_band_em() -> f64 {
    crate::vocabulary::vocabulary().reading_order.line_band_em
}

/// Against `reading_order.spanning_line_share`.
fn spanning_line_share() -> f64 {
    crate::vocabulary::vocabulary()
        .reading_order
        .spanning_line_share
}

/// Against `reading_order.detached_lines`.
fn detached_lines() -> f64 {
    crate::vocabulary::vocabulary().reading_order.detached_lines
}

/// Against `reading_order.column_balance`.
fn column_balance() -> f64 {
    crate::vocabulary::vocabulary().reading_order.column_balance
}

/// Against `reading_order.min_rule_em`.
fn min_rule_em() -> f64 {
    crate::vocabulary::vocabulary().reading_order.min_rule_em
}

/// Against `reading_order.rule_aspect`.
fn rule_aspect() -> f64 {
    crate::vocabulary::vocabulary().reading_order.rule_aspect
}

/// Against `engine.page_order_chars_max`.
fn page_order_chars_max() -> usize {
    crate::vocabulary::vocabulary().engine.page_order_chars_max
}

/// Against `engine.page_rules_max`.
fn page_rules_max() -> usize {
    crate::vocabulary::vocabulary().engine.page_rules_max
}

/// Against `engine.page_order_bands_max`.
fn page_order_bands_max() -> usize {
    crate::vocabulary::vocabulary().engine.page_order_bands_max
}

/// Where a character stands: the stretch of x it covers, the baseline it stands on and its size.
#[derive(Clone, Copy, Debug)]
struct Spot {
    x: f64,
    end: f64,
    y: f64,
    size: f64,
}

/// One glyph's text: the character it almost always is, in place, and the longer string a font's
/// mapping states for it when it states more than one — a ligature, a composed form.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Glyph {
    One(char),
    More(Box<str>),
}

impl Glyph {
    /// The glyph `text` names.
    fn of(text: &str) -> Self {
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(ch), None) => Self::One(ch),
            _ => Self::More(text.into()),
        }
    }

    /// Whether the glyph states no character at all: a font whose `/ToUnicode` map names the empty
    /// string. The page draws it but shows nothing, so it is neither a word nor the whitespace
    /// between two.
    fn is_empty(&self) -> bool {
        matches!(self, Self::More(text) if text.is_empty())
    }

    /// Whether the glyph is whitespace, which is what separates one word from the next. A glyph that
    /// states nothing is not whitespace, though its characters are vacuously all spaces.
    fn is_space(&self) -> bool {
        !self.is_empty() && self.chars().all(char::is_whitespace)
    }

    /// Its characters, in order.
    fn chars(&self) -> impl Iterator<Item = char> + '_ {
        let (one, more) = match self {
            Self::One(ch) => (Some(*ch), None),
            Self::More(text) => (None, Some(text.chars())),
        };
        one.into_iter().chain(more.into_iter().flatten())
    }

    /// Run `write` with the glyph's text, which a single character states in a buffer first.
    fn with_text<R>(&self, write: impl FnOnce(&str) -> R) -> R {
        match self {
            Self::One(ch) => {
                let mut buffer = [0; size_of::<char>()];
                write(ch.encode_utf8(&mut buffer))
            }
            Self::More(text) => write(text),
        }
    }
}

/// One drawn character, with what the pass is given for it.
struct Placed {
    /// The character as the pass decodes it: one grapheme, which may be more than one `char`.
    text: Glyph,
    /// The matrix, advance width and size it was drawn with. Replaying these through the pass
    /// reproduces its text exactly, which is what a page that keeps its arrival order needs.
    trm: Transform,
    width: f64,
    font_size: f64,
    /// Whether the content stream opened a shown string at this character, which is where the pass
    /// decides on a separator. It is recorded where the interpreter states it, so replaying the
    /// characters through the pass gives the pass's own text rather than a reconstruction of it.
    opens: bool,
}

impl Placed {
    /// Where the page shows the character, in points from the box's top-left corner after its own
    /// turn.
    fn shown(&self, page: &Display) -> Spot {
        page.shown(&self.trm, self.width, self.font_size)
    }
}

/// One word of a page: its characters, including the whitespace that follows it, and the extent of
/// its visible part.
struct Word {
    /// Whitespace that opened the word's draw. A shown string that states only whitespace leaves it
    /// waiting for the next word, so it belongs to the draw that word is split from rather than to
    /// the word before it: a draw dropped as a duplicate drops it too.
    lead: Vec<Placed>,
    chars: Vec<Placed>,
    /// The shown string the word was split out of. The split records it where it decides it, so a
    /// draw is never re-derived from the characters' own flags.
    draw: usize,
    /// The extent the page shows, which is what the layout is decided on.
    x0: f64,
    x1: f64,
    y: f64,
    size: f64,
    /// Whether whitespace has been seen after the word, so the next character starts a new one.
    closed: bool,
}

impl Word {
    fn new(ch: Placed, page: &Display, draw: usize) -> Self {
        let spot = ch.shown(page);
        Self {
            lead: Vec::new(),
            draw,
            x0: spot.x,
            x1: spot.end,
            y: spot.y,
            size: spot.size,
            chars: vec![ch],
            closed: false,
        }
    }

    /// Take `ch` into the word, widening the extent the page shows.
    fn push(&mut self, ch: Placed, page: &Display) {
        let spot = ch.shown(page);
        self.x0 = self.x0.min(spot.x);
        self.x1 = self.x1.max(spot.end);
        self.size = self.size.max(spot.size);
        self.chars.push(ch);
    }
}

/// Where a point the content stream states sits: where the text pass places it, and where the page
/// shows it. The two differ by the box's origin and by the page's own `/Rotate`, which the pass
/// does not apply.
#[derive(Clone, Copy, Debug)]
struct Display {
    /// The media box, in the coordinates the content stream states.
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    rotation: Rotation,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            width: 0.0,
            height: 0.0,
            rotation: Rotation::None,
        }
    }
}

impl Display {
    /// Where the page shows a point, in points from its top-left corner as a person sees it.
    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        let u = x - self.left;
        let v = self.top - y;
        match self.rotation {
            Rotation::None => (u, v),
            // A quarter turn clockwise puts the page's top-left corner at the top right.
            Rotation::Horizontal => (self.height - v, u),
            Rotation::Flipped => (self.width - u, self.height - v),
            Rotation::FlippedHorizontal => (v, self.width - u),
        }
    }

    /// Where the page shows a character drawn by `trm`: the stretch of x its advance covers, the
    /// baseline it stands on, and its size. The turn maps the advance's direction too, so a line
    /// drawn along the user-space y axis is horizontal on a quarter-turned page.
    fn shown(&self, trm: &Transform, width: f64, font_size: f64) -> Spot {
        let (x, y) = self.point(trm.m31, trm.m32);
        let advance = width * font_size;
        let (dx, _) = self.vector(trm.m11 * advance, trm.m12 * advance);
        Spot {
            x: x.min(x + dx),
            end: x.max(x + dx),
            y,
            size: shown_size(trm, font_size),
        }
    }

    /// The page-space direction of a vector the content stream states.
    fn vector(&self, a: f64, b: f64) -> (f64, f64) {
        // The pass's flip turns the y axis over; the page's turn then applies.
        let (u, v) = (a, -b);
        match self.rotation {
            Rotation::None => (u, v),
            Rotation::Horizontal => (-v, u),
            Rotation::Flipped => (-u, -v),
            Rotation::FlippedHorizontal => (v, -u),
        }
    }

    /// The size of the page as a person sees it, which the turns that swap its axes change.
    fn extents(&self) -> (f64, f64) {
        match self.rotation {
            Rotation::None | Rotation::Flipped => (self.width, self.height),
            Rotation::Horizontal | Rotation::FlippedHorizontal => (self.height, self.width),
        }
    }

    /// Whether the page shows `word`: its extent lies within the box, give or take a line's height,
    /// which is how far a glyph drawn at the very edge of the page reaches.
    fn holds(&self, word: &Word, size: f64) -> bool {
        let (width, height) = self.extents();
        word.x0 >= -size && word.x1 <= width + size && word.y >= -size && word.y <= height + size
    }

    /// Where the page shows a point a drawn path states, given the transform it is drawn with.
    fn shown_point(&self, ctm: &Transform, x: f64, y: f64) -> (f64, f64) {
        self.point(
            ctm.m11 * x + ctm.m21 * y + ctm.m31,
            ctm.m12 * x + ctm.m22 * y + ctm.m32,
        )
    }
}

/// A drawn straight line, as the box its ends make in the page's shown space: the page's own
/// statement that it is tabular, when one runs across the gutter two groups of lines would
/// otherwise be reordered on.
#[derive(Clone, Copy, Debug)]
struct Rule {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// The size of a character as the page shows it: the length of its advance per unit of text space.
/// The pass measures a matrix as an area, which a quarter turn makes negative, so the layout cannot
/// use the size the pass states.
fn shown_size(trm: &Transform, font_size: f64) -> f64 {
    let along = trm.m11.hypot(trm.m12);
    let across = trm.m21.hypot(trm.m22);
    font_size.abs() * if along > 0.0 { along } else { across }
}

/// Where the emitter stands: the far end of the last character it wrote, and the line it was on.
#[derive(Clone, Copy, Debug)]
struct State {
    last_end: f64,
    last_y: f64,
}

/// The text pass's own spacing thresholds, in multiples of the type size: `PlainTextOutput` breaks a
/// line at a move of `LINE_BREAK_EM` down the page or `HALF_EM` back to the left, and separates two
/// words at `WORD_GAP_EM`. A reconstructed order needs the same rules, so they are named as the
/// pass's own rather than rediscovered.
const LINE_BREAK_EM: f64 = 1.5;
const HALF_EM: f64 = 0.5;
const WORD_GAP_EM: f64 = 0.1;

/// The pass's own spacing rules, which decide where a line ends and where a word is separated, with
/// the differences a reconstructed order needs: the reconstruction knows where its lines are, so
/// the first word of one is always broken from whatever stands before it — the pass's own rules
/// would join it to a line that stopped short of it — and the space it would add before text
/// standing to the right is left out, because it would open the line rather than separate a word.
/// A line start still takes the pass's second break when it also moves far enough down the page,
/// which is how the pass states a paragraph rather than a line.
fn separate(text: &mut String, state: &State, spot: &Spot, line_start: bool) {
    let moved = (spot.y - state.last_y).abs();
    let mut broke = false;
    if moved > spot.size * LINE_BREAK_EM {
        text.push('\n');
        broke = true;
    }
    if spot.x < state.last_end && moved > spot.size * HALF_EM {
        text.push('\n');
        broke = true;
    }
    if line_start && !broke {
        text.push('\n');
    }
    if !line_start && spot.x > state.last_end + spot.size * WORD_GAP_EM {
        text.push(' ');
    }
}

/// Write one character where the page shows it, and move the emitter past it.
fn place(text: &mut String, state: &mut Option<State>, ch: &Placed, spot: &Spot) {
    ch.text.with_text(|glyph| text.push_str(glyph));
    *state = Some(State {
        last_end: spot.end,
        last_y: spot.y,
    });
}

/// Write one word, deciding on a separator exactly where the pass does: before the first character
/// of a shown string, wherever that string's characters ended up, and at the start of a line the
/// reconstruction moved the word to. The first word of the page opens it, so nothing precedes it.
/// The whitespace a word's draw opened with is part of the word, so a line start breaks before it
/// rather than leaving it at the end of the line above.
fn write_word(
    text: &mut String,
    state: &mut Option<State>,
    word: &Word,
    line_start: bool,
    page: &Display,
) {
    for (position, ch) in word.lead.iter().chain(&word.chars).enumerate() {
        let starts_line = position == 0 && line_start;
        let spot = ch.shown(page);
        if let Some(state) = state.as_ref()
            && (starts_line || ch.opens)
        {
            separate(text, state, &spot, starts_line);
        }
        place(text, state, ch, &spot);
    }
}

/// Write a page's words in the order the reconstruction established.
fn write_in_order(text: &mut String, words: &[Word], order: &[Vec<usize>], page: &Display) {
    let mut state: Option<State> = None;
    for line in order {
        for (position, index) in line.iter().enumerate() {
            write_word(text, &mut state, &words[*index], position == 0, page);
        }
    }
}

/// Write a page's characters in the order they arrived, through the text pass itself: each character
/// carries the matrix, advance and size it was drawn with and whether a shown string opened at it,
/// so the pass's own separators are a consequence rather than a reconstruction. A word `keep`
/// rejects is a duplicate draw and is left out — the one place the content of the delivered text
/// differs from the pass's. `text` is written from its start, so the caller hands it empty. The pass
/// writes into a `String`, which cannot fail; a failure would leave the text as far as it got, which
/// is what the page delivers.
fn write_arrival(text: &mut String, words: &[Word], keep: &[bool], media: &MediaBox) {
    let mut pass = PlainTextOutput::new(&mut *text);
    let _ = pass.begin_page(1, media, None);
    for (index, word) in words.iter().enumerate() {
        if !keep[index] {
            continue;
        }
        for ch in word.lead.iter().chain(&word.chars) {
            draw(&mut pass, ch);
        }
    }
    let _ = pass.end_page();
}

/// Draw one character through the pass, opening a word where the content stream did: its matrix,
/// advance and size are the content stream's, and the character spacing is not carried because the
/// pass reads none.
fn draw(pass: &mut PlainTextOutput<&mut String>, ch: &Placed) {
    ch.text.with_text(|text| {
        if ch.opens {
            let _ = pass.begin_word();
        }
        let _ = pass.output_character(&ch.trm, ch.width, 0.0, ch.font_size, text);
    });
}

/// A page's text, collected as it is drawn and delivered in the order a person reads it.
pub(super) struct TextLayout<'a, 'b> {
    /// The text pass, which writes the page's text in the order its content stream states it. Every
    /// character the page shows is forwarded to it as it is drawn, so the page's arrival order is
    /// the pass's own text rather than a replay of it, and a page past the buffer bound is still
    /// read once.
    pass: &'a mut PlainTextOutput<&'b mut String>,
    /// The part of the page a crop box leaves visible, if it hides any of it.
    visible: Option<VisibleArea>,
    /// The same area as the page shows it, which is where a drawn line is judged.
    shown_visible: Option<(f64, f64, f64, f64)>,
    /// The page's rotation, applied when the page begins.
    rotation: Rotation,
    /// The page's box as the pass states it, which its own replay needs.
    media: MediaBox,
    display: Display,
    words: Vec<Word>,
    /// The characters the buffer holds, against [`page_order_chars_max`].
    chars: usize,
    /// The characters of the shown string being collected.
    run: Vec<Placed>,
    /// Which shown string the walk is in, counted as the strings arrive. A word records the one it
    /// was split out of, so a draw is never re-derived from the characters' own flags.
    draw: usize,
    /// Whether the content stream has opened a shown string whose first character is still to come,
    /// which is where the pass decides on a separator.
    opens: bool,
    /// Whitespace that opened a shown string and has no word after it yet: it belongs to the word
    /// the next string draws, not to the one before it.
    pending: Vec<Placed>,
    /// The straight lines the page draws, against [`page_rules_max`].
    rules: Vec<Rule>,
    /// Whether it drew more of them than the bound keeps, so it cannot be ruled out tabular.
    rules_full: bool,
    /// Whether the page outgrew the buffer: nothing is kept, and the pass's own text is delivered.
    overgrown: bool,
}

impl<'a, 'b> TextLayout<'a, 'b> {
    pub(super) fn new(
        pass: &'a mut PlainTextOutput<&'b mut String>,
        visible: Option<VisibleArea>,
        rotation: Rotation,
    ) -> Self {
        Self {
            pass,
            visible,
            shown_visible: None,
            rotation,
            media: MediaBox {
                llx: 0.0,
                lly: 0.0,
                urx: 0.0,
                ury: 0.0,
            },
            display: Display::default(),
            words: Vec::new(),
            chars: 0,
            run: Vec::new(),
            draw: 0,
            opens: false,
            pending: Vec::new(),
            rules: Vec::new(),
            rules_full: false,
            overgrown: false,
        }
    }

    /// Take what the page collected, once the pass has walked it. `None` for a page that outgrew the
    /// buffer: nothing was kept, and the pass's own text is the page's. The caller runs this
    /// contained: a failure here leaves nothing to deliver, and the page delivers the pass's text.
    pub(super) fn take_collected(&mut self) -> Option<Collected> {
        if self.overgrown {
            return None;
        }
        self.split_run();
        Some(Collected {
            words: std::mem::take(&mut self.words),
            rules: std::mem::take(&mut self.rules),
            rules_full: self.rules_full,
            display: self.display,
            media: self.media,
        })
    }

    /// Split the shown string just collected into words.
    fn split_run(&mut self) {
        if self.run.is_empty() {
            return;
        }
        let page = self.display;
        let run = std::mem::take(&mut self.run);
        let mut word: Option<Word> = None;
        for ch in run {
            // Whitespace, and a glyph that states nothing, make no word of their own.
            if ch.text.is_empty() || ch.text.is_space() {
                if ch.opens {
                    // Whitespace opening a shown string belongs to the word that string draws: a
                    // draw dropped as a duplicate drops it too.
                    self.pending.push(ch);
                } else if let Some(word) = word.as_mut() {
                    word.closed |= ch.text.is_space();
                    word.chars.push(ch);
                } else {
                    // Whitespace between two words of the same draw belongs to the word before it.
                    self.lead(ch);
                }
                continue;
            }
            if let Some(current) = word.as_mut().filter(|current| !current.closed) {
                current.push(ch, &page);
                continue;
            }
            if let Some(done) = word.take() {
                self.words.push(done);
            }
            let mut fresh = Word::new(ch, &page, self.draw);
            fresh.lead = std::mem::take(&mut self.pending);
            word = Some(fresh);
        }
        if let Some(done) = word {
            self.words.push(done);
        }
    }

    /// Place whitespace that has no word before it in its draw: it belongs to the word before it, or
    /// waits for the page's first word.
    fn lead(&mut self, ch: Placed) {
        match self.words.last_mut() {
            Some(word) => word.chars.push(ch),
            None => self.pending.push(ch),
        }
    }

    /// Record the straight lines a stroked path draws, in the page's shown space: a page that rules
    /// its rows says so with them, and a page that sets two columns of prose draws none. A line the
    /// page's crop box hides is no more shown than a character it hides.
    fn note_strokes(&mut self, ctm: &Transform, path: &Path) {
        if self.overgrown || self.rules_full {
            return;
        }
        let page = self.display;
        let mut from: Option<(f64, f64)> = None;
        let mut start: Option<(f64, f64)> = None;
        for op in &path.ops {
            match *op {
                PathOp::MoveTo(x, y) => {
                    from = Some(page.shown_point(ctm, x, y));
                    start = from;
                }
                PathOp::LineTo(x, y) => {
                    let to = page.shown_point(ctm, x, y);
                    if let Some(from) = from {
                        self.note_rule(from, to);
                    }
                    from = Some(to);
                }
                PathOp::Rect(x, y, width, height) => {
                    let corners = [
                        page.shown_point(ctm, x, y),
                        page.shown_point(ctm, x + width, y),
                        page.shown_point(ctm, x + width, y + height),
                        page.shown_point(ctm, x, y + height),
                    ];
                    for (index, corner) in corners.iter().enumerate() {
                        self.note_rule(*corner, corners[(index + 1) % corners.len()]);
                    }
                    from = Some(corners[0]);
                }
                PathOp::Close => {
                    if let (Some(from), Some(start)) = (from, start) {
                        self.note_rule(from, start);
                    }
                    from = start;
                }
                // A curve states no straight line, so a rule is never one.
                PathOp::CurveTo(..) => from = None,
            }
        }
    }

    /// Record a filled path that is a thin box: a table's border is often drawn as one. The test is
    /// the shape's aspect, against `rule_aspect`: a fill many times longer than it is thick is a
    /// line, and a band too thick for its length is not. A band thin enough to pass the test is
    /// recorded as a rule, which only keeps the page's arrival order.
    fn note_fill(&mut self, ctm: &Transform, path: &Path) {
        if self.overgrown || self.rules_full {
            return;
        }
        let page = self.display;
        let mut area: Option<(f64, f64, f64, f64)> = None;
        let mut grow = |(x, y): (f64, f64)| {
            let (x0, y0, x1, y1) = area.unwrap_or((x, y, x, y));
            area = Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
        };
        for op in &path.ops {
            match *op {
                PathOp::MoveTo(x, y) | PathOp::LineTo(x, y) => grow(page.shown_point(ctm, x, y)),
                PathOp::Rect(x, y, width, height) => {
                    for (x, y) in [
                        (x, y),
                        (x + width, y),
                        (x + width, y + height),
                        (x, y + height),
                    ] {
                        grow(page.shown_point(ctm, x, y));
                    }
                }
                // A curve's control points stand outside what it draws, so its box is the corners
                // the path states around it: a path of curves alone has none, and is no rule.
                PathOp::CurveTo(..) | PathOp::Close => {}
            }
        }
        let Some((x0, y0, x1, y1)) = area else {
            return;
        };
        let (wide, tall) = (x1 - x0, y1 - y0);
        let aspect = rule_aspect();
        if wide >= tall {
            if tall * aspect <= wide {
                self.note_rule((x0, y0.midpoint(y1)), (x1, y0.midpoint(y1)));
            }
        } else if wide * aspect <= tall {
            self.note_rule((x0.midpoint(x1), y0), (x0.midpoint(x1), y1));
        }
    }

    /// Keep one drawn line, against [`page_rules_max`]. A line the page's crop box does not show is
    /// no rule of the page's; a page that draws more than the bound is one it cannot rule out
    /// tabular, so it keeps the order it arrived in.
    fn note_rule(&mut self, from: (f64, f64), to: (f64, f64)) {
        if self.rules_full
            || !(from.0.is_finite() && from.1.is_finite() && to.0.is_finite() && to.1.is_finite())
            || self.shown_visible.is_some_and(|(x0, y0, x1, y1)| {
                let (left, top) = (from.0.min(to.0), from.1.min(to.1));
                let (right, bottom) = (from.0.max(to.0), from.1.max(to.1));
                let slack = crop_edge_slack();
                right < x0 - slack || left > x1 + slack || bottom < y0 - slack || top > y1 + slack
            })
        {
            return;
        }
        if self.rules.len() >= page_rules_max() {
            self.rules_full = true;
            self.rules = Vec::new();
            return;
        }
        self.rules.push(Rule {
            x0: from.0.min(to.0),
            y0: from.1.min(to.1),
            x1: from.0.max(to.0),
            y1: from.1.max(to.1),
        });
    }
}

/// What one page's walk collected: its words, its rules and the page they were read on. It is
/// delivered after the pass has released the text buffer, so a page whose order or duplicate draws
/// change its text is written into the buffer the pass filled rather than into a second copy of it.
pub(super) struct Collected {
    words: Vec<Word>,
    rules: Vec<Rule>,
    rules_full: bool,
    display: Display,
    media: MediaBox,
}

impl Collected {
    /// Write the page's text into `text`, the buffer the pass filled: unchanged when the page keeps
    /// the order it arrived in with every draw, and rewritten otherwise. The caller runs this
    /// contained: a failure leaves whatever `text` holds — the pass's text if the failure came
    /// before the rewrite, or the part of the rewritten text written so far.
    pub(super) fn deliver(self, text: &mut String) {
        let keep = suppress_duplicates(&self.words);
        match layout(
            &self.words,
            &keep,
            &self.display,
            &self.rules,
            self.rules_full,
        ) {
            Some(order) => {
                text.clear();
                write_in_order(text, &self.words, &order, &self.display);
            }
            None if keep.iter().all(|&keep| keep) => {}
            // A duplicate draw is left out, so the text is written again without it — the one
            // place the content of the delivered text differs from the pass's.
            None => {
                text.clear();
                write_arrival(text, &self.words, &keep, &self.media);
            }
        }
    }
}

impl OutputDev for TextLayout<'_, '_> {
    fn begin_page(
        &mut self,
        page: u32,
        media_box: &MediaBox,
        art_box: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.media = *media_box;
        self.display = Display {
            left: media_box.llx,
            top: media_box.ury,
            width: media_box.urx - media_box.llx,
            height: media_box.ury - media_box.lly,
            rotation: self.rotation,
        };
        self.shown_visible = self.visible.map(|visible| {
            let (x0, y0, x1, y1) = visible.bounds();
            let (ax, ay) = self.display.point(x0, y0);
            let (bx, by) = self.display.point(x1, y1);
            (ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
        });
        let _ = self.pass.begin_page(page, media_box, art_box);
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        let _ = self.pass.end_page();
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        spacing: f64,
        font_size: f64,
        text: &str,
    ) -> Result<(), OutputError> {
        if self
            .visible
            .is_some_and(|visible| !visible.shows(trm, width, font_size))
        {
            return Ok(());
        }
        // The pass sees every character the page shows, in the order it arrives, so the page's own
        // text is the pass's rather than a replay of it — whatever the reconstruction decides.
        let _ = self
            .pass
            .output_character(trm, width, spacing, font_size, text);
        if self.overgrown {
            return Ok(());
        }
        let placed = Placed {
            text: Glyph::of(text),
            trm: *trm,
            width,
            font_size,
            opens: std::mem::take(&mut self.opens),
        };
        // A glyph whose mapping states nothing draws no character, but the pass still advances its
        // state for it — the separator it writes before the next character is measured from it — so
        // it is kept like any other draw and counted like one, which is what keeps a page of them
        // from outgrowing the buffer while the bound counts nothing.
        self.chars += placed.text.chars().count().max(1);
        if self.chars > page_order_chars_max() {
            // The page outgrew the buffer: nothing more is kept, and the pass's own text — the
            // order it arrived in, every draw of it — is what the page delivers.
            self.overgrown = true;
            self.words = Vec::new();
            self.run = Vec::new();
            self.pending = Vec::new();
            return Ok(());
        }
        self.run.push(placed);
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        self.split_run();
        self.draw += 1;
        self.opens = true;
        let _ = self.pass.begin_word();
        Ok(())
    }

    fn end_word(&mut self) -> Result<(), OutputError> {
        self.split_run();
        let _ = self.pass.end_word();
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), OutputError> {
        let _ = self.pass.end_line();
        Ok(())
    }

    fn stroke(
        &mut self,
        ctm: &Transform,
        _colorspace: &pdf_extract::ColorSpace,
        _color: &[f64],
        path: &Path,
    ) -> Result<(), OutputError> {
        self.note_strokes(ctm, path);
        Ok(())
    }

    fn fill(
        &mut self,
        ctm: &Transform,
        _colorspace: &pdf_extract::ColorSpace,
        _color: &[f64],
        path: &Path,
    ) -> Result<(), OutputError> {
        self.note_fill(ctm, path);
        Ok(())
    }
}

/// Which words to deliver: `false` for a draw that repeats a draw kept before it, against
/// `reading_order.duplicate_draw_pt`. The draws kept so far are keyed by their place and text, one
/// per key, so a page that stacks thousands of draws on one spot costs a lookup each rather than a
/// comparison with every one of them.
fn suppress_duplicates(words: &[Word]) -> Vec<bool> {
    let tolerance = duplicate_draw_pt();
    let mut keep = vec![true; words.len()];
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return keep;
    }
    let mut seen: HashMap<(i64, i64, u64), (usize, usize)> = HashMap::new();
    for (first, last) in draws(words) {
        let anchor = &words[first];
        if !anchor.x0.is_finite() || !anchor.y.is_finite() {
            continue;
        }
        let (x, y) = (bucket(anchor.x0, tolerance), bucket(anchor.y, tolerance));
        let text = digest(&words[first..last]);
        let mut duplicate = false;
        'near: for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(&(kept, kept_last)) =
                    seen.get(&(x.saturating_add(dx), y.saturating_add(dy), text))
                else {
                    continue;
                };
                let original = &words[kept];
                if (original.x0 - anchor.x0).abs() <= tolerance
                    && (original.y - anchor.y).abs() <= tolerance
                    && same_text(&words[kept..kept_last], &words[first..last])
                {
                    duplicate = true;
                    break 'near;
                }
            }
        }
        if duplicate {
            keep[first..last].fill(false);
        } else {
            // The first candidate a key holds stays: a digest collision must not replace it.
            seen.entry((x, y, text)).or_insert((first, last));
        }
    }
    keep
}

/// The draws a page makes, as ranges of its words: a draw is one shown string, and each word belongs
/// to the string it was split out of.
fn draws(words: &[Word]) -> Vec<(usize, usize)> {
    let mut draws: Vec<(usize, usize)> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        match draws.last_mut() {
            Some((first, last)) if words[*first].draw == word.draw => *last = index + 1,
            _ => draws.push((index, index + 1)),
        }
    }
    draws
}

/// A draw's characters, without the whitespace that ends it: one copy of a drawn string may end
/// where another has a space.
fn drawn(words: &[Word]) -> impl Iterator<Item = &Placed> {
    let mut count = words.iter().map(|word| word.chars.len()).sum::<usize>();
    for ch in words.iter().rev().flat_map(|word| word.chars.iter().rev()) {
        if !(ch.text.is_space() || ch.text.is_empty()) {
            break;
        }
        count -= 1;
    }
    words.iter().flat_map(|word| word.chars.iter()).take(count)
}

/// Whether two draws are the same text, character for character.
fn same_text(left: &[Word], right: &[Word]) -> bool {
    let mut left = drawn(left);
    let mut right = drawn(right);
    loop {
        match (left.next(), right.next()) {
            (Some(left), Some(right)) if left.text == right.text => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

/// The cell of the page's grid `value` falls in, a cell being one `duplicate_draw_pt` wide.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a coordinate far past any page, clamped rather than wrapped"
)]
fn bucket(value: f64, tolerance: f64) -> i64 {
    (value / tolerance).clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i64
}

/// A digest of a draw's characters, so a lookup compares only draws that could be the same text.
fn digest(words: &[Word]) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for ch in drawn(words) {
        ch.text.hash(&mut hasher);
    }
    hasher.finish()
}

/// One line of the page: its words in the order the content stream states them, and the extent its
/// visible part occupies.
struct Line {
    words: Vec<usize>,
    /// The stretches of x its words cover, merged: the ink its row states. A line split out of
    /// another row's line carries none, because only a row's own line is measured against a gutter.
    spans: Vec<(f64, f64)>,
    x0: f64,
    x1: f64,
    y: f64,
}

/// Group the words into lines, top to bottom, each line's words in the order they arrived in.
fn lines_of(words: &[Word], kept: &[usize]) -> Vec<Line> {
    let mut order: Vec<usize> = kept.to_vec();
    order.sort_by(|left, right| words[*left].y.total_cmp(&words[*right].y));
    let band = line_band_em();
    let mut lines: Vec<Line> = Vec::new();
    // The largest size among the words of the line being built, which is how far from its first
    // baseline a word may stand and still belong to it.
    let mut size = 0.0_f64;
    for index in order {
        let word = &words[index];
        match lines.last_mut() {
            Some(line) if (word.y - line.y).abs() <= word.size.max(size) * band => {
                line.words.push(index);
                line.spans.push((word.x0, word.x1));
                line.x0 = line.x0.min(word.x0);
                line.x1 = line.x1.max(word.x1);
            }
            _ => {
                lines.push(Line {
                    words: vec![index],
                    spans: vec![(word.x0, word.x1)],
                    x0: word.x0,
                    x1: word.x1,
                    y: word.y,
                });
                size = 0.0;
            }
        }
        size = size.max(word.size);
    }
    for line in &mut lines {
        // The words of a line keep the order the content stream states them in: grouping them by
        // baseline must not reorder a superscript, or a word a converter set a fraction of a point
        // off the one beside it.
        line.words.sort_unstable();
        line.spans.sort_by(|left, right| left.0.total_cmp(&right.0));
        let mut merged: Vec<(f64, f64)> = Vec::with_capacity(line.spans.len());
        for (x0, x1) in line.spans.drain(..) {
            match merged.last_mut() {
                Some(last) if x0 <= last.1 => last.1 = last.1.max(x1),
                _ => merged.push((x0, x1)),
            }
        }
        line.spans = merged;
    }
    lines
}

/// The page's own type size: the median word size, or `None` when the page states none that can be
/// measured.
fn type_size(words: &[Word], kept: &[usize]) -> Option<f64> {
    let mut sizes: Vec<f64> = kept
        .iter()
        .map(|index| words[*index].size)
        .filter(|size| size.is_finite())
        .collect();
    if sizes.is_empty() {
        return None;
    }
    sizes.sort_by(f64::total_cmp);
    let middle = sizes[sizes.len() / 2];
    (middle > 0.0).then_some(middle)
}

/// What a set of a column's words says about it: how many lines they form, how many words they
/// hold, and how much of the width they have they fill.
#[derive(Clone, Copy)]
struct Measure {
    lines: usize,
    words: usize,
    /// The sum of the lines' own widths, which against their extent is how much of it they fill.
    widths: f64,
    x0: f64,
    x1: f64,
}

impl Measure {
    fn empty() -> Self {
        Self {
            lines: 0,
            words: 0,
            widths: 0.0,
            x0: f64::INFINITY,
            x1: f64::NEG_INFINITY,
        }
    }

    /// What the lines themselves measure.
    fn of(lines: &[Line]) -> Self {
        let mut measure = Self::empty();
        for line in lines {
            measure.lines += 1;
            measure.words += line.words.len();
            measure.widths += line.x1 - line.x0;
            measure.x0 = measure.x0.min(line.x0);
            measure.x1 = measure.x1.max(line.x1);
        }
        measure
    }

    /// The width the measure occupies, or zero when it holds nothing.
    fn width(&self) -> f64 {
        (self.x1 - self.x0).max(0.0)
    }
}

/// Whether a column reads as prose: enough lines, each long enough and filling enough of the width
/// it has, that a person reads it as running text rather than as a table's cells or a label and its
/// value.
#[expect(
    clippy::cast_precision_loss,
    reason = "a page holds far fewer lines than an f64 states exactly"
)]
fn reads_as_prose(measure: &Measure, width: f64) -> bool {
    if measure.lines < min_lines_per_column() || !width.is_finite() || width <= 0.0 {
        return false;
    }
    if measure.words < measure.lines * min_words_per_line() {
        return false;
    }
    measure.widths / (measure.lines as f64 * width) >= prose_fill()
}

/// Where a band's edge is in the sweep: a line's ink or a word starting or ending there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    InkStart,
    InkEnd,
    WordStart,
    WordEnd,
}

/// A band of whitespace between the columns' text, and how many words lie wholly on each side of it.
struct Band {
    start: f64,
    end: f64,
    before: usize,
    after: usize,
}

/// Whether a line runs the width of the text block as one stretch of text — a title, an abstract, a
/// note — rather than as one column's line. A row that holds two columns' lines is as wide as the
/// block, so it is the gap a gutter leaves in it that tells the two apart.
fn spans_block(line: &Line, block: f64, min_width: f64) -> bool {
    line.x1 - line.x0 >= block * spanning_line_share()
        && line
            .spans
            .windows(2)
            .all(|pair| pair[1].0 - pair[0].1 < min_width)
}

/// The vertical gutters of whitespace that may separate columns: the stretches of x that none of
/// the columns' lines has ink in, wide enough to be a gutter, and that have prose on both sides of
/// them.
///
/// The sweep counts the words wholly on each side of every band as it goes, so a band with too few
/// of them for a column of prose is dismissed without looking at the page's lines again. Each band
/// that survives costs a pass over the page's lines for each of its sides, so a page with more of
/// them than `page_order_bands_max` establishes no layout at all.
fn gutters(lines: &[Line], words: &[Word], min_width: f64) -> Vec<(f64, f64)> {
    // The text block: the stretch of the page the page's own text occupies, which is the width a
    // line of the whole block runs across.
    let (block_x0, block_x1) = lines
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |extent, line| {
            (extent.0.min(line.x0), extent.1.max(line.x1))
        });
    let block = block_x1 - block_x0;
    let columns: Vec<&Line> = lines
        .iter()
        .filter(|line| !spans_block(line, block, min_width))
        .collect();
    if columns.len() < min_lines_per_column() {
        return Vec::new();
    }
    let mut events: Vec<(f64, Edge)> = Vec::new();
    let mut total = 0;
    for line in &columns {
        for (x0, x1) in &line.spans {
            events.push((*x0, Edge::InkStart));
            events.push((*x1, Edge::InkEnd));
        }
        for index in &line.words {
            events.push((words[*index].x0, Edge::WordStart));
            events.push((words[*index].x1, Edge::WordEnd));
        }
        total += line.words.len();
    }
    events.sort_by(|left, right| left.0.total_cmp(&right.0));
    // A band opens where the lines' ink stops and closes where it starts again, so the sweep knows
    // the words wholly left of its left edge and wholly right of its right edge.
    let mut bands: Vec<Band> = Vec::new();
    let mut band: Option<(f64, usize)> = None;
    let mut covering = 0i32;
    let mut left = 0usize;
    let mut right = total;
    let mut index = 0;
    while index < events.len() {
        let x = events[index].0;
        // The words that start here are on the band's right side, so the count is read before the
        // sweep takes them.
        let right_before = right;
        while index < events.len() && events[index].0.to_bits() == x.to_bits() {
            match events[index].1 {
                Edge::InkStart => covering += 1,
                Edge::InkEnd => covering -= 1,
                Edge::WordStart => right -= 1,
                Edge::WordEnd => left += 1,
            }
            index += 1;
        }
        if covering > 0 {
            if let Some((start, before)) = band.take() {
                bands.push(Band {
                    start,
                    end: x,
                    before,
                    after: right_before,
                });
            }
        } else if band.is_none() {
            band = Some((x, left));
        }
    }
    // A band that runs to the page's edge has no text on that side of it.
    let least = min_lines_per_column() * min_words_per_line();
    let mut gutters = Vec::new();
    let mut measured = 0;
    for band in bands {
        if band.end - band.start < min_width || band.before < least || band.after < least {
            continue;
        }
        measured += 1;
        if measured > page_order_bands_max() {
            return Vec::new();
        }
        // The lines that run across the band say nothing about either side of it.
        let edges = (band.start, band.end);
        let before = measure(lines, words, edges, |word| word.x1 <= band.start);
        let after = measure(lines, words, edges, |word| word.x0 >= band.end);
        if reads_as_prose(&before, before.width()) && reads_as_prose(&after, after.width()) {
            gutters.push(edges);
        }
    }
    gutters
}

/// What the words on one side of a band measure, leaving out the lines that run across it. A line's
/// width is the stretch its words on that side cover, spaces between them included, which is what
/// the fill of a column of prose is measured against.
fn measure(
    lines: &[Line],
    words: &[Word],
    band: (f64, f64),
    belongs: impl Fn(&Word) -> bool,
) -> Measure {
    let mut measure = Measure::empty();
    for line in lines {
        if crosses(line, band) {
            continue;
        }
        let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut on_side = false;
        for index in &line.words {
            let word = &words[*index];
            if belongs(word) {
                on_side = true;
                measure.words += 1;
                x0 = x0.min(word.x0);
                x1 = x1.max(word.x1);
            }
        }
        if on_side {
            measure.lines += 1;
            measure.widths += x1 - x0;
            measure.x0 = measure.x0.min(x0);
            measure.x1 = measure.x1.max(x1);
        }
    }
    measure
}

/// The column a point of the page belongs to: the last column whose left edge it reaches. A gutter
/// is empty of the columns' ink, so only a zero-width glyph can start in one, and it goes to the
/// column before the gutter.
fn column_at(bounds: &[(f64, f64)], x: f64) -> usize {
    bounds.iter().rposition(|(left, _)| x >= *left).unwrap_or(0)
}

/// Whether the page is written right to left: its strong characters are mostly right-to-left ones,
/// so its columns are read from the right. The classification is the one the crate's own text
/// ordering uses, so a page's column order and a paragraph's direction cannot disagree.
fn reads_right_to_left(words: &[Word], kept: &[usize]) -> bool {
    let mut right = 0usize;
    let mut left = 0usize;
    for index in kept {
        for ch in &words[*index].chars {
            for c in ch.text.chars() {
                match Direction::of(c) {
                    Some(Direction::Rtl) => right += 1,
                    Some(Direction::Ltr) => left += 1,
                    None => {}
                }
            }
        }
    }
    right > left
}

/// One line built from a set of words, or `None` for no words at all. It carries no ink: a line
/// split out of a row's own line is only ever counted as one of a column's lines.
fn line_of(words: &[Word], indices: &[usize]) -> Option<Line> {
    let mut line = Line {
        words: indices.to_vec(),
        spans: Vec::new(),
        x0: f64::INFINITY,
        x1: f64::NEG_INFINITY,
        y: f64::INFINITY,
    };
    for index in indices {
        let word = &words[*index];
        line.x0 = line.x0.min(word.x0);
        line.x1 = line.x1.max(word.x1);
        line.y = line.y.min(word.y);
    }
    (!indices.is_empty()).then_some(line)
}

/// Whether a line reaches across a gutter — a line of the whole page, such as a title — rather than
/// standing on one side of it or stopping on both. A line reaches across when it stands on both
/// sides and its ink covers the gutter, with no gap wide enough to be one. A gutter is empty of ink,
/// so a row of two columns' lines never reaches across it, however ragged either column's right edge
/// is.
fn crosses(line: &Line, gutter: (f64, f64)) -> bool {
    line.x0 <= gutter.0
        && line.x1 >= gutter.1
        && !line
            .spans
            .windows(2)
            .any(|pair| pair[0].1 <= gutter.0 && pair[1].0 >= gutter.1)
}

/// The columns, left to right: the text before the first gutter, between each pair, and after the
/// last.
fn bounds_of(gutters: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut bounds: Vec<(f64, f64)> = Vec::new();
    let mut start = f64::NEG_INFINITY;
    for (left, right) in gutters {
        bounds.push((start, *left));
        start = *right;
    }
    bounds.push((start, f64::INFINITY));
    bounds
}

/// Sort the page's lines into the columns they belong to, and the lines of the whole page that
/// belong to none of them — including a column's own line that stands apart from it, such as a page
/// number under the columns.
fn partition(
    lines: Vec<Line>,
    words: &[Word],
    bounds: &[(f64, f64)],
    gutters: &[(f64, f64)],
) -> (Vec<Vec<Line>>, Vec<Line>) {
    let mut columns: Vec<Vec<Line>> = bounds.iter().map(|_| Vec::new()).collect();
    let mut spanning: Vec<Line> = Vec::new();
    for line in lines {
        if let Some(column) = bounds
            .iter()
            .position(|(left, right)| line.x0 >= *left && line.x1 <= *right)
        {
            columns[column].push(line);
            continue;
        }
        // A line whose words run across a gutter is a line of the whole page, read where it stands.
        if gutters.iter().any(|gutter| crosses(&line, *gutter)) {
            spanning.push(line);
            continue;
        }
        // Otherwise the line is one row of the columns' own text — two columns' lines that share a
        // baseline, or a line whose last word reaches past the gutter's left edge. Each of its words
        // belongs to the column it stands in.
        let mut parts: Vec<Vec<usize>> = bounds.iter().map(|_| Vec::new()).collect();
        for index in &line.words {
            parts[column_at(bounds, words[*index].x0)].push(*index);
        }
        for (column, part) in parts.iter().enumerate() {
            if let Some(line) = line_of(words, part) {
                columns[column].push(line);
            }
        }
    }
    detach(&mut columns, &mut spanning);
    (columns, spanning)
}

/// The topmost and bottommost baseline of a set of lines, or `None` when it holds none.
fn extent<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Option<(f64, f64)> {
    let mut extent: Option<(f64, f64)> = None;
    for line in lines {
        extent = Some(match extent {
            Some((top, bottom)) => (top.min(line.y), bottom.max(line.y)),
            None => (line.y, line.y),
        });
    }
    extent
}

/// Move the lines a column's own text does not hold into the page's own: a run at one of a column's
/// ends, standing outside the text of every other column and narrower than `reading_order.prose_fill`
/// of the column's widest line, is one of the page's own lines rather than the column's last or
/// first. A run moves whole, so a note of several lines is read with the page's own too. Every run
/// is judged against the extents the columns had before any run moved, so the columns' own text is
/// the same measure whatever order they are visited in.
fn detach(columns: &mut [Vec<Line>], spanning: &mut Vec<Line>) {
    let spans: Vec<Option<(f64, f64)>> = columns.iter().map(extent).collect();
    for (index, lines) in columns.iter_mut().enumerate() {
        let (top, bottom) = spans
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .filter_map(|(_, span)| *span)
            .fold(
                (f64::INFINITY, f64::NEG_INFINITY),
                |(top, bottom), (first, last)| (top.min(first), bottom.max(last)),
            );
        if !(top.is_finite() && bottom.is_finite()) {
            continue;
        }
        let mut ordered = std::mem::take(lines);
        ordered.sort_by(|left, right| left.y.total_cmp(&right.y));
        let ys: Vec<f64> = ordered.iter().map(|line| line.y).collect();
        let Some(spacing) = median_gap(&ys) else {
            *lines = ordered;
            continue;
        };
        let widest = ordered
            .iter()
            .map(|line| line.x1 - line.x0)
            .fold(0.0, f64::max);
        // Where the column's own spacing stops joining its lines: only a run at the first or the last
        // of them can be the page's own lines.
        let apart = spacing * detached_lines();
        let mut off = vec![false; ordered.len()];
        let mut start = 0;
        for position in 1..=ys.len() {
            if position < ys.len() && ys[position] - ys[position - 1] <= apart {
                continue;
            }
            let run = &ordered[start..position];
            let ends = start == 0 || position == ys.len();
            let outside = run.iter().all(|line| line.y < top || line.y > bottom);
            let short = run
                .iter()
                .all(|line| line.x1 - line.x0 < widest * prose_fill());
            if ends && outside && short {
                off[start..position].fill(true);
            }
            start = position;
        }
        for (line, off) in ordered.into_iter().zip(off) {
            if off {
                spanning.push(line);
            } else {
                lines.push(line);
            }
        }
    }
}

/// The middle spacing between a column's own lines, in points, or `None` for a column of one.
fn median_gap(ys: &[f64]) -> Option<f64> {
    let mut gaps: Vec<f64> = ys.windows(2).map(|pair| pair[1] - pair[0]).collect();
    if gaps.is_empty() {
        return None;
    }
    gaps.sort_by(f64::total_cmp);
    Some(gaps[gaps.len() / 2])
}

/// The page's lines in the order a person reads them: down each column in turn, with a line of the
/// whole page read above the columns, below them, or between two bands of them.
fn order_of(columns: &[Vec<Line>], spanning: &[Line], right_to_left: bool) -> Vec<Vec<usize>> {
    let (top, bottom) =
        extent(columns.iter().flatten()).unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
    let mut above: Vec<usize> = Vec::new();
    let mut below: Vec<usize> = Vec::new();
    let mut cuts: Vec<usize> = Vec::new();
    for (index, line) in spanning.iter().enumerate() {
        if line.y < top {
            above.push(index);
        } else if line.y > bottom {
            below.push(index);
        } else {
            cuts.push(index);
        }
    }
    for group in [&mut above, &mut below, &mut cuts] {
        group.sort_by(|left, right| spanning[*left].y.total_cmp(&spanning[*right].y));
    }
    let mut order_of_columns: Vec<usize> = (0..columns.len()).collect();
    if right_to_left {
        order_of_columns.reverse();
    }
    // Each column's lines top to bottom; the band a line falls in is how many full-width lines stand
    // above it, which the sorted list answers by binary search.
    let sorted: Vec<Vec<&Line>> = columns
        .iter()
        .map(|lines| {
            let mut lines: Vec<&Line> = lines.iter().collect();
            lines.sort_by(|left, right| left.y.total_cmp(&right.y));
            lines
        })
        .collect();
    let mut order: Vec<Vec<usize>> = Vec::new();
    for index in above {
        order.push(spanning[index].words.clone());
    }
    for band in 0..=cuts.len() {
        for column in &order_of_columns {
            let lines = &sorted[*column];
            let start = match band.checked_sub(1).and_then(|before| cuts.get(before)) {
                Some(cut) => lines.partition_point(|line| line.y < spanning[*cut].y),
                None => 0,
            };
            let end = match cuts.get(band) {
                Some(cut) => lines.partition_point(|line| line.y < spanning[*cut].y),
                None => lines.len(),
            };
            for line in &lines[start..end] {
                order.push(line.words.clone());
            }
        }
        if let Some(cut) = cuts.get(band) {
            order.push(spanning[*cut].words.clone());
        }
    }
    for index in below {
        order.push(spanning[index].words.clone());
    }
    order
}

/// The page's words in the order a person reads them, or `None` when its layout is not unambiguous
/// enough to establish one — which leaves the order it arrived in.
fn layout(
    words: &[Word],
    keep: &[bool],
    page: &Display,
    rules: &[Rule],
    rules_full: bool,
) -> Option<Vec<Vec<usize>>> {
    let kept: Vec<usize> = (0..words.len()).filter(|index| keep[*index]).collect();
    let size = type_size(words, &kept)?;
    // Text the page does not show — a word at a coordinate outside its box — is no part of the
    // page's layout, and a page that states some keeps the order it arrived in.
    if kept.iter().any(|index| !page.holds(&words[*index], size)) {
        return None;
    }
    let lines = lines_of(words, &kept);
    if lines.len() < min_lines_per_column() {
        return None;
    }
    let min_width = size * min_gutter_em();
    let gutters = gutters(&lines, words, min_width);
    if gutters.is_empty() {
        return None;
    }
    let bounds = bounds_of(&gutters);
    let (columns, spanning) = partition(lines, words, &bounds, &gutters);
    let measured: Vec<(Measure, f64)> = columns
        .iter()
        .enumerate()
        .map(|(column, lines)| {
            let measure = Measure::of(lines);
            let (left, right) = bounds[column];
            (measure, measure.x1.min(right) - measure.x0.max(left))
        })
        .collect();
    // Every column must read as prose, or the page is not one a person reads column by column.
    if measured
        .iter()
        .any(|(measure, width)| !reads_as_prose(measure, *width))
    {
        return None;
    }
    // The columns must be of comparable width: a page whose sides are that unequal is a column of
    // text beside a narrow one, and reading it down one side and then the other would split the wide
    // column's text between two orders rather than delivering either.
    let widest = measured
        .iter()
        .map(|(measure, _)| measure.width())
        .fold(0.0, f64::max);
    if measured
        .iter()
        .any(|(measure, _)| measure.width() < widest * column_balance())
    {
        return None;
    }
    // A page that rules the rows it would otherwise be reordered on is tabular, and one that drew
    // more rules than the bound keeps cannot be ruled out tabular: both keep the order they arrived
    // in. A table whose cells hold prose and which draws no ruling line is not distinguishable from
    // two columns of prose, and is reordered.
    if rules_full || ruled(rules, &columns, &gutters, size) {
        return None;
    }
    Some(order_of(
        &columns,
        &spanning,
        reads_right_to_left(words, &kept),
    ))
}

/// Whether the page draws a ruling line between the groups of lines it would otherwise reorder: a
/// row rule across a gutter, standing between two of the columns' lines, or a column rule down a
/// gutter, running beside them.
fn ruled(rules: &[Rule], columns: &[Vec<Line>], gutters: &[(f64, f64)], size: f64) -> bool {
    let Some((top, bottom)) = extent(columns.iter().flatten()) else {
        return false;
    };
    let least = size * min_rule_em();
    rules.iter().any(|rule| {
        let (wide, tall) = (rule.x1 - rule.x0, rule.y1 - rule.y0);
        if wide.max(tall) < least {
            return false;
        }
        if wide >= tall {
            rule.y0 > top
                && rule.y1 < bottom
                && gutters
                    .iter()
                    .any(|(left, right)| rule.x0 <= *left && rule.x1 >= *right)
        } else {
            rule.y0 <= top
                && rule.y1 >= bottom
                && gutters
                    .iter()
                    .any(|(left, right)| rule.x0 >= *left && rule.x1 <= *right)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The next draw id a fixture word gets: each fixture word is a shown string of its own, so no
    /// two are the same draw unless a fixture makes them one. Counted per test thread, so a
    /// fixture's ids do not depend on what another test drew.
    fn next_draw() -> usize {
        thread_local! {
            static NEXT: Cell<usize> = const { Cell::new(0) };
        }
        NEXT.with(|next| {
            let draw = next.get();
            next.set(draw + 1);
            draw
        })
    }

    /// One word of `width` points at `(x, y)`, `size` points tall, on an unturned page whose text
    /// the pass places where the page shows it. Each is a shown string of its own, as a word drawn
    /// by one `Tj` is.
    fn word(text: &str, x: f64, y: f64, size: f64, width: f64) -> Word {
        let page = page();
        Word::new(
            Placed {
                text: Glyph::of(text),
                trm: Transform::row_major(1.0, 0.0, 0.0, 1.0, x, page.height - y),
                width: width / size,
                font_size: size,
                opens: true,
            },
            &page,
            next_draw(),
        )
    }

    /// A line of words laid end to end from `x`, each `width` points wide.
    fn line(texts: &[&str], x: f64, y: f64, size: f64, width: f64) -> Vec<Word> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a fixture line holds a handful of words"
        )]
        texts
            .iter()
            .enumerate()
            .map(|(index, text)| word(text, x + index as f64 * width, y, size, width))
            .collect()
    }

    /// A line of words drawn as one shown string: only its first character opens the string, as a
    /// line drawn by one `Tj` is, and every word belongs to that string's draw.
    fn drawn_line(texts: &[&str], x: f64, y: f64, size: f64, width: f64) -> Vec<Word> {
        let mut words = line(texts, x, y, size, width);
        let draw = words[0].draw;
        for word in &mut words {
            word.draw = draw;
        }
        words
            .into_iter()
            .enumerate()
            .map(|(index, mut word)| {
                for (position, ch) in word.chars.iter_mut().enumerate() {
                    ch.opens = index == 0 && position == 0;
                }
                word
            })
            .collect()
    }

    /// A line of words laid end to end from `x`, each `width` points wide except the last, which is
    /// `last` wide: a column of such lines has the ragged right edge an ordinary page has.
    fn ragged_line(texts: &[&str], x: f64, y: f64, size: f64, width: f64, last: f64) -> Vec<Word> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a fixture line holds a handful of words"
        )]
        texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let end = index + 1 == texts.len();
                word(
                    text,
                    x + index as f64 * width,
                    y,
                    size,
                    if end { last } else { width },
                )
            })
            .collect()
    }

    /// The page the fixtures are drawn on: 612 by 792 points, unturned.
    fn page() -> Display {
        Display {
            left: 0.0,
            top: 792.0,
            width: 612.0,
            height: 792.0,
            rotation: Rotation::None,
        }
    }

    /// The words `layout` puts in reading order, as their texts, or `None` when it established
    /// none.
    fn order(words: &[Word]) -> Option<Vec<String>> {
        layout(words, &vec![true; words.len()], &page(), &[], false).map(|lines| {
            lines
                .into_iter()
                .flatten()
                .map(|index| words[index].chars[0].text.chars().collect::<String>())
                .collect()
        })
    }

    /// A page with a full-width title, two ragged columns of prose, and a full-width note: the shape
    /// a person reads title first, then the left column, then the right, then the note.
    fn two_columns_with_title() -> Vec<Word> {
        let mut words = line(
            &["T1", "T2", "T3", "T4", "T5", "T6"],
            72.0,
            100.0,
            10.0,
            78.0,
        );
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            let ragged = 36.0 - f64::from(row % 3) * 9.0;
            words.extend(ragged_line(
                &["a", "b", "c", "d", "e", "f"],
                72.0,
                y,
                10.0,
                36.0,
                ragged,
            ));
            words.extend(ragged_line(
                &["g", "h", "i", "j", "k", "l"],
                302.0,
                y,
                10.0,
                36.0,
                36.0 - f64::from((row + 1) % 3) * 9.0,
            ));
        }
        words.extend(line(
            &["N1", "N2", "N3", "N4", "N5", "N6"],
            72.0,
            300.0,
            10.0,
            78.0,
        ));
        words
    }

    #[test]
    fn a_two_column_page_is_read_column_by_column() {
        let words = two_columns_with_title();
        let order = order(&words).expect("a two-column page has an order");
        assert_eq!(order[0], "T1", "the title is read first: {order:?}");
        assert_eq!(
            order[6], "a",
            "the left column follows the title: {order:?}"
        );
        assert_eq!(
            &order[6..11],
            ["a", "b", "c", "d", "e"],
            "the left column runs down before the right one starts: {order:?}"
        );
        assert_eq!(
            order[42], "g",
            "the right column follows the left one whole: {order:?}"
        );
        assert_eq!(order[78], "N1", "the note is read last: {order:?}");
    }

    #[test]
    fn a_single_column_page_keeps_the_order_it_arrived_in() {
        let mut words = Vec::new();
        for row in 0..10 {
            let y = 100.0 + f64::from(row) * 14.0;
            words.extend(line(&["a", "b", "c", "d", "e", "f"], 72.0, y, 10.0, 78.0));
        }
        assert_eq!(order(&words), None);
    }

    #[test]
    fn a_table_and_a_label_and_value_page_keep_the_order_they_arrived_in() {
        // Two columns of short cells — a table, which a person reads each row across — and a column
        // of labels beside a column of values: neither side of the gutter holds a column of prose.
        let page = |left: &[&str], right: &[&str]| {
            let mut words = Vec::new();
            for row in 0..10 {
                let y = 100.0 + f64::from(row) * 14.0;
                words.extend(line(left, 72.0, y, 10.0, 36.0));
                words.extend(line(right, 302.0, y, 10.0, 36.0));
            }
            words
        };
        assert_eq!(order(&page(&["Item"], &["12.00"])), None);
        assert_eq!(order(&page(&["Total"], &["1", "234", "56"])), None);
    }

    /// The two columns of prose of [`two_columns_with_title`] without its title and note: two
    /// groups of lines a person would otherwise be read down.
    fn two_columns_of_prose() -> Vec<Word> {
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            words.extend(ragged_line(
                &["a", "b", "c", "d", "e", "f"],
                72.0,
                y,
                10.0,
                36.0,
                36.0 - f64::from(row % 3) * 9.0,
            ));
            words.extend(ragged_line(
                &["g", "h", "i", "j", "k", "l"],
                302.0,
                y,
                10.0,
                36.0,
                36.0 - f64::from((row + 1) % 3) * 9.0,
            ));
        }
        words
    }

    #[test]
    fn a_table_of_prose_cells_that_rules_its_rows_keeps_the_order_it_arrived_in() {
        let words = two_columns_of_prose();
        assert!(
            layout(&words, &vec![true; words.len()], &page(), &[], false).is_some(),
            "the same lines without a ruling line read as two columns of prose"
        );
        // A row rule across the gutter, between two of the columns' lines: the page says it is a
        // table, and a person reads each row across.
        let rule = Rule {
            x0: 72.0,
            y0: 150.0,
            x1: 372.0,
            y1: 150.0,
        };
        assert_eq!(
            layout(&words, &vec![true; words.len()], &page(), &[rule], false),
            None
        );
    }

    #[test]
    fn a_rule_above_or_below_the_columns_leaves_them_columns() {
        // A rule under the title and one over the note is what a two-column page draws without
        // being a table: it is not between the columns' own lines.
        let words = two_columns_of_prose();
        let rules = [
            Rule {
                x0: 72.0,
                y0: 110.0,
                x1: 372.0,
                y1: 110.0,
            },
            Rule {
                x0: 72.0,
                y0: 400.0,
                x1: 372.0,
                y1: 400.0,
            },
        ];
        assert!(
            layout(&words, &vec![true; words.len()], &page(), &rules, false).is_some(),
            "a rule outside the columns' text says nothing about them"
        );
    }

    #[test]
    fn a_column_rule_down_the_gutter_keeps_the_order_it_arrived_in() {
        let words = two_columns_of_prose();
        let rule = Rule {
            x0: 295.0,
            y0: 125.0,
            x1: 295.0,
            y1: 215.0,
        };
        assert_eq!(
            layout(&words, &vec![true; words.len()], &page(), &[rule], false),
            None
        );
    }

    #[test]
    fn a_page_that_draws_more_rules_than_the_bound_keeps_the_order_it_arrived_in() {
        // The producer's half of the bound: a page that draws more lines than it keeps is one the
        // bound cannot rule out tabular, and the lines it kept are dropped with the verdict.
        let (_, (rules, full)) = laid_out(Rotation::None, |layout| {
            let over = u32::try_from(page_rules_max() + 1).expect("the bound is far below a u32");
            for index in 0..over {
                let y = f64::from(index);
                layout.note_rule((0.0, y), (100.0, y));
            }
            (std::mem::take(&mut layout.rules), layout.rules_full)
        });
        assert!(full, "the page says it drew more than the bound");
        assert!(
            rules.is_empty(),
            "the lines it kept are dropped with the verdict"
        );
        let words = two_columns_of_prose();
        assert_eq!(
            layout(&words, &vec![true; words.len()], &page(), &rules, full),
            None
        );
    }

    #[test]
    fn a_rule_the_crop_box_hides_is_no_rule_of_the_page() {
        // A rule outside the crop box is as absent as a character outside it: a table whose borders
        // the page does not show says nothing about the page's order.
        let visible = VisibleArea {
            crop: hayro_current::hayro_syntax::object::Rect::new(0.0, 0.0, 300.0, 792.0),
        };
        let mut text = String::new();
        let mut pass = PlainTextOutput::new(&mut text);
        let mut layout = TextLayout::new(&mut pass, Some(visible), Rotation::None);
        let _ = layout.begin_page(1, &media(), None);
        let (left, top) = layout.display.point(10.0, 100.0);
        let (left_end, _) = layout.display.point(200.0, 100.0);
        let (right, _) = layout.display.point(400.0, 100.0);
        let (right_end, _) = layout.display.point(500.0, 100.0);
        layout.note_rule((left, top), (left_end, top));
        layout.note_rule((right, top), (right_end, top));
        assert_eq!(
            layout.rules.len(),
            1,
            "only the rule the page shows is kept: {:?}",
            layout.rules
        );
    }

    #[test]
    fn a_short_underline_is_no_ruling_line() {
        let words = two_columns_of_prose();
        // An underline under a word of the left column, and one under a word of the right: short,
        // and inside one column, so neither says the page is tabular.
        let rules = [
            Rule {
                x0: 72.0,
                y0: 150.0,
                x1: 100.0,
                y1: 150.0,
            },
            Rule {
                x0: 302.0,
                y0: 150.0,
                x1: 330.0,
                y1: 150.0,
            },
        ];
        assert!(layout(&words, &vec![true; words.len()], &page(), &rules, false).is_some());
    }

    #[test]
    fn three_columns_are_read_in_column_order() {
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            let ragged = 26.0 - f64::from(row % 3) * 6.0;
            words.extend(ragged_line(
                &["a", "b", "c", "d", "e", "f"],
                40.0,
                y,
                10.0,
                26.0,
                ragged,
            ));
            words.extend(ragged_line(
                &["g", "h", "i", "j", "k", "l"],
                240.0,
                y,
                10.0,
                26.0,
                26.0 - f64::from((row + 1) % 3) * 6.0,
            ));
            words.extend(ragged_line(
                &["m", "n", "o", "p", "q", "r"],
                440.0,
                y,
                10.0,
                26.0,
                26.0 - f64::from((row + 2) % 3) * 6.0,
            ));
        }
        let order = order(&words).expect("a three-column page has an order");
        assert_eq!(&order[0..6], ["a", "b", "c", "d", "e", "f"], "{order:?}");
        assert_eq!(
            order[36], "g",
            "the second column follows the first: {order:?}"
        );
        assert_eq!(
            order[72], "m",
            "the third column follows the second: {order:?}"
        );
    }

    #[test]
    fn a_right_to_left_page_is_read_from_its_right_hand_column() {
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            words.extend(ragged_line(
                &[
                    "\u{0627}", "\u{0628}", "\u{062A}", "\u{062B}", "\u{062A}", "\u{062B}",
                ],
                72.0,
                y,
                10.0,
                36.0,
                36.0 - f64::from(row % 3) * 9.0,
            ));
            words.extend(ragged_line(
                &[
                    "\u{062C}", "\u{062D}", "\u{062E}", "\u{062F}", "\u{062E}", "\u{062F}",
                ],
                302.0,
                y,
                10.0,
                36.0,
                36.0 - f64::from((row + 1) % 3) * 9.0,
            ));
        }
        let order = order(&words).expect("a right-to-left page has an order");
        assert_eq!(
            order[0], "\u{062C}",
            "the right-hand column is read first: {order:?}"
        );
        assert_eq!(
            order[36], "\u{0627}",
            "the left-hand column follows it: {order:?}"
        );
    }

    #[test]
    fn a_line_that_spans_the_columns_is_read_between_them() {
        let mut words = two_columns_with_title();
        // A full-width line inside the columns' own band, which separates two bands of columns.
        words.extend(line(
            &["S1", "S2", "S3", "S4", "S5", "S6"],
            72.0,
            165.0,
            10.0,
            78.0,
        ));
        let order = order(&words).expect("a two-column page has an order");
        let spanning = order
            .iter()
            .position(|text| text == "S1")
            .expect("the line is delivered");
        assert!(
            spanning
                > order
                    .iter()
                    .position(|text| text == "g")
                    .expect("right column"),
            "the line comes after both columns above it: {order:?}"
        );
        assert!(
            spanning
                < order
                    .iter()
                    .rposition(|text| text == "a")
                    .expect("left column"),
            "and before both columns below it: {order:?}"
        );
    }

    #[test]
    fn a_rotated_page_is_judged_as_a_person_sees_it() {
        // A portrait page turned a quarter clockwise for display: the user-space top-left corner
        // is displayed at the top right, and the far side of the page at the bottom left.
        let page = |rotation| Display {
            left: 0.0,
            top: 792.0,
            width: 612.0,
            height: 792.0,
            rotation,
        };
        assert_eq!(page(Rotation::None).point(72.0, 700.0), (72.0, 92.0));
        assert_eq!(page(Rotation::Horizontal).point(72.0, 700.0), (700.0, 72.0));
        assert_eq!(page(Rotation::Flipped).point(72.0, 700.0), (540.0, 700.0));
        assert_eq!(
            page(Rotation::FlippedHorizontal).point(72.0, 700.0),
            (92.0, 540.0)
        );
        // A line drawn along the user-space y axis is horizontal on the quarter-turned page, and
        // the size the layout measures is the size a person sees, not the area the pass computes.
        let turned = page(Rotation::Horizontal);
        let trm = Transform::row_major(0.0, 1.0, -1.0, 0.0, 100.0, 200.0);
        assert_eq!(shown_size(&trm, 10.0), 10.0);
        let shown = turned.shown(&trm, 0.5, 10.0);
        assert_eq!(
            (shown.x, shown.end, shown.y, shown.size),
            (200.0, 205.0, 100.0, 10.0),
            "the character is placed where the turned page shows it, advancing to the right"
        );
        // The other quarter turn swaps the axes too, and a line drawn along the user-space y axis
        // runs the other way up the page.
        let turned = page(Rotation::FlippedHorizontal);
        let trm = Transform::row_major(0.0, -1.0, 1.0, 0.0, 100.0, 200.0);
        let shown = turned.shown(&trm, 0.5, 10.0);
        assert_eq!(
            (shown.x, shown.end, shown.y, shown.size),
            (592.0, 597.0, 512.0, 10.0),
            "the character advances to the right on this turn as well"
        );
        assert_eq!(
            turned.extents(),
            (792.0, 612.0),
            "a quarter turn makes the page as wide as it is tall"
        );
    }

    #[test]
    fn a_quarter_turned_page_holds_text_beyond_the_width_it_states() {
        // A quarter turn makes the page as wide as it is tall, so a column a person sees on it may
        // stand beyond the width the page states in its own coordinates.
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            words.extend(line(&["a", "b", "c", "d", "e"], 72.0, y, 10.0, 24.0));
            words.extend(line(&["g", "h", "i", "j", "k"], 650.0, y, 10.0, 24.0));
        }
        let kept = vec![true; words.len()];
        let turned = Display {
            rotation: Rotation::Horizontal,
            ..page()
        };
        assert!(
            layout(&words, &kept, &turned, &[], false).is_some(),
            "the turned page holds both columns"
        );
        assert_eq!(
            layout(&words, &kept, &page(), &[], false),
            None,
            "the page's own coordinates do not hold the second one"
        );
    }

    #[test]
    fn a_column_whose_words_are_spaced_out_still_reads_as_prose() {
        // A column is measured by the stretch its lines cover, the spaces between their words
        // included: a justified line spaces its words out and still fills its measure.
        #[expect(
            clippy::cast_precision_loss,
            reason = "a fixture line holds a handful of words"
        )]
        let spaced = |texts: &[&str], x: f64, y: f64| -> Vec<Word> {
            texts
                .iter()
                .enumerate()
                .map(|(index, text)| word(text, x + index as f64 * 40.0, y, 10.0, 20.0))
                .collect()
        };
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            words.extend(spaced(&["a", "b", "c", "d", "e"], 72.0, y));
            words.extend(spaced(&["g", "h", "i", "j", "k"], 302.0, y));
        }
        let order = order(&words).expect("a two-column page of spaced words has an order");
        assert_eq!(order[0], "a", "{order:?}");
        assert_eq!(
            order[30], "g",
            "the right column follows the left one: {order:?}"
        );
    }

    #[test]
    fn a_copy_whose_trailing_space_differs_is_still_one_draw() {
        let mut copy = word("one", 72.0, 100.0, 10.0, 20.0);
        // The same word drawn again, with the space that follows it drawn by the copy as well.
        let page = page();
        copy.push(
            Placed {
                text: Glyph::of(" "),
                trm: Transform::row_major(1.0, 0.0, 0.0, 1.0, 92.0, page.height - 100.0),
                width: 0.5,
                font_size: 10.0,
                opens: false,
            },
            &page,
        );
        let words = [word("one", 72.0, 100.0, 10.0, 20.0), copy];
        assert_eq!(
            suppress_duplicates(&words),
            [true, false],
            "the whitespace that follows a word is not part of it"
        );
    }

    #[test]
    fn two_columns_with_unlevel_baselines_are_read_column_by_column() {
        // The columns' lines do not share a baseline, so each column's rows are lines of their own:
        // the gutter is still the band no line reaches into, and the columns still read in turn.
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            words.extend(line(&["a", "b", "c", "d", "e", "f"], 72.0, y, 10.0, 36.0));
            words.extend(line(
                &["g", "h", "i", "j", "k", "l"],
                302.0,
                y + 6.0,
                10.0,
                36.0,
            ));
        }
        let order = order(&words).expect("a two-column page has an order");
        assert_eq!(order[0], "a", "{order:?}");
        assert_eq!(
            order[36], "g",
            "the right column follows the left one: {order:?}"
        );
    }

    #[test]
    fn a_page_whose_abstract_runs_over_its_gutter_is_still_read_column_by_column() {
        // A title, an abstract and a note are lines of the whole block: they run across the gutter
        // without being a column's line, so the columns still read in turn however many of them
        // there are.
        let mut words = Vec::new();
        for line_number in 0..4 {
            words.extend(line(
                &["A1", "A2", "A3", "A4", "A5", "A6"],
                72.0,
                100.0 + f64::from(line_number) * 14.0,
                10.0,
                78.0,
            ));
        }
        for row in 0..6 {
            let y = 180.0 + f64::from(row) * 14.0;
            words.extend(line(&["a", "b", "c", "d", "e", "f"], 72.0, y, 10.0, 36.0));
            words.extend(line(&["g", "h", "i", "j", "k", "l"], 332.0, y, 10.0, 36.0));
        }
        for line_number in 0..3 {
            words.extend(line(
                &["N1", "N2", "N3", "N4", "N5", "N6"],
                72.0,
                280.0 + f64::from(line_number) * 14.0,
                10.0,
                78.0,
            ));
        }
        let order = order(&words).expect("a two-column page has an order");
        assert_eq!(order[0], "A1", "the abstract is read first: {order:?}");
        assert_eq!(
            order[24], "a",
            "the left column follows the abstract: {order:?}"
        );
        assert_eq!(
            order[60], "g",
            "the right column follows the left one: {order:?}"
        );
        assert_eq!(
            order[96], "N1",
            "the note is read after the columns: {order:?}"
        );
    }

    #[test]
    fn a_page_with_more_candidate_gutters_than_the_bound_establishes_no_layout() {
        // Seventy narrow columns of prose, each separated from the next by a gap wide enough to be a
        // gutter: every gap is a candidate, and every one with prose on both sides would be taken
        // for a gutter. Measuring them all is what the bound exists to stop, so a page past it keeps
        // the order it arrived in rather than costing the reading its own work.
        const COLUMNS: u32 = 70;
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 100.0 + f64::from(row) * 4.0;
            for column in 0..COLUMNS {
                let x = 4.0 + f64::from(column) * 8.5;
                for index in 0..5 {
                    words.push(word("a", x + f64::from(index) * 1.4, y, 1.0, 1.1));
                }
            }
        }
        let all = vec![true; words.len()];
        assert_eq!(
            layout(&words, &all, &page(), &[], false),
            None,
            "a page of more candidates than the bound keeps establishes no layout"
        );
    }

    #[test]
    fn a_short_note_of_several_lines_is_read_after_the_columns() {
        // A short note under both columns, set apart from the left column's last line: every line of
        // it is one of the page's own lines, not just the first, so the whole run is read after the
        // columns rather than between them.
        let mut words = two_columns_of_prose();
        for (row, first) in ["F", "G", "H"].into_iter().enumerate() {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a fixture line holds a handful of words"
            )]
            let y = 250.0 + row as f64 * 12.0;
            words.extend(line(
                &[
                    &format!("{first}1"),
                    &format!("{first}2"),
                    &format!("{first}3"),
                    &format!("{first}4"),
                ],
                72.0,
                y,
                10.0,
                25.0,
            ));
        }
        let order = order(&words).expect("a two-column page has an order");
        assert_eq!(order.last().map(String::as_str), Some("H4"), "{order:?}");
        assert!(
            order.iter().position(|text| text == "F1") > order.iter().rposition(|text| text == "l"),
            "the note follows both columns: {order:?}"
        );
    }

    #[test]
    fn a_paragraph_gap_inside_a_column_keeps_its_lines_where_they_are() {
        // A heading standing between two paragraphs of the left column, below the shorter right
        // column's last line: it is the column's own text, not one of the page's own lines, so it is
        // read where the column puts it rather than after the right column.
        let mut words = Vec::new();
        let rows = |words: &mut Vec<Word>, prefix: &str, x: f64, y0: f64, rows: u32| {
            for row in 0..rows {
                let y = y0 + f64::from(row) * 14.0;
                let length = [6, 5, 6, 4, 6, 5][row as usize];
                for index in 0..length {
                    words.push(word(
                        &format!("{prefix}{row}_{index}"),
                        x + f64::from(index) * 36.0,
                        y,
                        10.0,
                        36.0,
                    ));
                }
            }
        };
        rows(&mut words, "a", 72.0, 130.0, 6);
        words.push(word("H", 72.0, 256.0, 10.0, 20.0));
        rows(&mut words, "m", 72.0, 316.0, 6);
        rows(&mut words, "g", 302.0, 130.0, 6);
        let order = order(&words).expect("a two-column page has an order");
        assert!(
            order.iter().position(|text| text == "H")
                < order.iter().position(|text| text == "g0_0"),
            "the heading stays in the left column: {order:?}"
        );
    }

    #[test]
    fn a_zero_width_word_in_the_gutter_is_delivered_with_the_column_before_it() {
        // A glyph with no advance shows nothing, so the gutter's sweep cannot see it and the word it
        // makes can start inside the gutter. It is still delivered, with the column before the
        // gutter, rather than moved out of its line: a page never loses a word to its layout. The
        // columns' baselines differ, so the word's line is one column's own.
        let mut words = Vec::new();
        for row in 0..6 {
            let y = 130.0 + f64::from(row) * 14.0;
            words.extend(line(&["a", "b", "c", "d", "e", "f"], 72.0, y, 10.0, 36.0));
            words.extend(line(
                &["g", "h", "i", "j", "k", "l"],
                302.0,
                y + 6.0,
                10.0,
                36.0,
            ));
        }
        words.push(word("z", 295.0, 158.0, 10.0, 0.0));
        let order = order(&words).expect("the gutter still stands");
        let at = |text: &str| {
            order
                .iter()
                .position(|word| word == text)
                .unwrap_or_else(|| panic!("{text} is delivered: {order:?}"))
        };
        assert!(
            at("f") < at("z") && at("z") < at("g"),
            "the word stays on its own line in the left column: {order:?}"
        );
    }

    #[test]
    fn a_page_number_above_the_columns_is_read_before_them() {
        // A page number standing above both columns, set apart from them and narrower than a line
        // of the column's prose, is one of the page's own lines: a person reads it before the
        // columns, not after the column it happens to stand over.
        let mut words = two_columns_of_prose();
        words.extend(line(&["9"], 560.0, 60.0, 10.0, 6.0));
        let order = order(&words).expect("a two-column page has an order");
        assert_eq!(order[0], "9", "{order:?}");
    }

    #[test]
    fn a_page_number_centred_in_the_gutter_establishes_no_layout() {
        // A short line standing in the gutter's own x-range is ink like any other, so it splits the
        // gutter into bands too narrow to be one, and the page keeps the order it arrived in. The
        // sweep cannot tell such a line from a column's without the gutter it hides.
        let mut words = two_columns_of_prose();
        words.extend(line(&["7"], 294.0, 250.0, 10.0, 6.0));
        assert_eq!(
            order(&words),
            None,
            "a centred page number leaves no gutter to establish"
        );
    }

    #[test]
    fn a_page_of_two_unequal_columns_establishes_no_layout() {
        // Two columns of very unequal width are not two columns a person reads one after the other:
        // the wide one's lines are most of the text block, so set aside they would leave a gutter
        // inside the wide column and split its text between the two orders. The page keeps the order
        // it arrived in.
        let page = |long_row: Option<u32>| {
            let mut words = Vec::new();
            for row in 0..12_u32 {
                let y = 130.0 + f64::from(row) * 14.0;
                let length = if Some(row) == long_row {
                    27
                } else if row % 2 == 0 {
                    22
                } else {
                    23
                };
                for index in 0..length {
                    words.push(word(
                        &format!("l{row}_{index}"),
                        72.0 + f64::from(index) * 16.0,
                        y,
                        10.0,
                        16.0,
                    ));
                }
                for index in 0..6 {
                    words.push(word(
                        &format!("r{row}_{index}"),
                        512.0 + f64::from(index) * 16.0,
                        y,
                        10.0,
                        16.0,
                    ));
                }
            }
            words
        };
        assert_eq!(
            order(&page(None)),
            None,
            "a wide column beside a narrow one is no layout to establish"
        );
        assert_eq!(
            order(&page(Some(5))),
            None,
            "nor is one whose line runs up to the other column"
        );
    }

    #[test]
    fn a_ragged_two_column_page_is_read_column_by_column() {
        // The left column's lines are ragged: the longest of them ends well past where the band the
        // others leave opens, and the row it shares with the right column is still a row of two
        // columns' lines rather than one line spliced across both.
        let mut words = Vec::new();
        for row in 0..6_u32 {
            let y = 130.0 + f64::from(row) * 14.0;
            let length = [5, 6, 7, 5, 6, 5][row as usize];
            for index in 0..length {
                words.push(word(
                    &format!("l{row}{index}"),
                    72.0 + f64::from(index) * 24.0,
                    y,
                    10.0,
                    24.0,
                ));
            }
            for index in 0..6 {
                words.push(word(
                    &format!("r{row}{index}"),
                    332.0 + f64::from(index) * 24.0,
                    y,
                    10.0,
                    24.0,
                ));
            }
        }
        let order = order(&words).expect("a two-column page has an order");
        assert_eq!(order[0], "l00", "the left column is read first: {order:?}");
        assert_eq!(
            order[33], "l54",
            "the left column runs down to its last word: {order:?}"
        );
        assert_eq!(
            order[34], "r00",
            "the right column follows the left one whole: {order:?}"
        );
    }

    #[test]
    fn a_word_at_an_impossible_coordinate_is_no_cause_for_alarm() {
        let words = vec![
            word("one", 1e300, 1e300, 10.0, 20.0),
            word("one", 1e300, 1e300, 10.0, 20.0),
            word("one", f64::INFINITY, f64::NAN, 10.0, 20.0),
        ];
        assert_eq!(
            suppress_duplicates(&words),
            [true, false, true],
            "the copy at the same place is one draw, and a place no number states is kept"
        );
    }

    #[test]
    fn a_lines_words_keep_the_order_the_page_states_them_in() {
        // A superscript, a smaller word or a converter's fraction of a point is still one line, and
        // grouping the words by baseline must not reorder them: a person reads them in the order the
        // page states them in.
        let words = vec![
            word("one", 72.0, 100.0, 10.0, 28.0),
            word("two", 100.0, 100.4, 10.0, 28.0),
            word("three", 128.0, 99.8, 10.0, 34.0),
        ];
        let lines = lines_of(&words, &[0, 1, 2]);
        assert_eq!(lines.len(), 1, "the words are one line");
        assert_eq!(
            lines[0].words,
            [0, 1, 2],
            "and they keep the order they arrived in"
        );
    }

    #[test]
    fn a_page_that_states_text_off_itself_keeps_the_order_it_arrived_in() {
        // A word at a coordinate the page does not hold is no part of its layout, and the text the
        // page does show is not reordered around it.
        let mut words = two_columns_with_title();
        words.extend(line(&["off"], 1e9, 1e9, 10.0, 20.0));
        assert_eq!(order(&words), None);
    }

    #[test]
    fn the_same_text_drawn_elsewhere_stays() {
        let words = vec![
            word("one", 72.0, 100.0, 10.0, 20.0),
            word("one", 72.0, 120.0, 10.0, 20.0),
            word("one", 200.0, 100.0, 10.0, 20.0),
        ];
        assert_eq!(suppress_duplicates(&words), [true, true, true]);
    }

    #[test]
    fn a_line_drawn_again_at_its_own_place_is_delivered_once() {
        let mut words = drawn_line(&["S03", "aaa", "bbb"], 72.0, 100.0, 10.0, 24.0);
        words.extend(drawn_line(&["S03", "aaa", "bbb"], 72.0, 100.0, 10.0, 24.0));
        assert_eq!(
            suppress_duplicates(&words),
            [true, true, true, false, false, false],
            "the copy of the whole draw is dropped, and the first one is kept whole"
        );
    }

    #[test]
    fn two_lines_overprinted_on_one_spot_keep_every_word_of_both() {
        // Two different lines drawn at the same place are overprinting, which is content: a draw is
        // the unit, so the words the two have in common are not taken for a repeat of one another.
        let mut words = drawn_line(&["S03", "aaa", "bbb"], 72.0, 100.0, 10.0, 24.0);
        words.extend(drawn_line(&["S04", "aaa", "bbb"], 72.0, 100.0, 10.0, 24.0));
        assert_eq!(
            suppress_duplicates(&words),
            [true; 6],
            "neither draw is a repeat of the other, so every word of both stays"
        );
    }

    /// The page the fixtures are drawn on, as the pass states it.
    fn media() -> MediaBox {
        MediaBox {
            llx: 0.0,
            lly: 0.0,
            urx: 612.0,
            ury: 792.0,
        }
    }

    /// Drive one page through the layout: `walk` draws it, and what it returns comes back with the
    /// text the page delivers.
    fn laid_out<T>(
        rotation: Rotation,
        walk: impl FnOnce(&mut TextLayout<'_, '_>) -> T,
    ) -> (String, T) {
        let mut text = String::new();
        let (recorded, collected) = {
            let mut pass = PlainTextOutput::new(&mut text);
            let mut layout = TextLayout::new(&mut pass, None, rotation);
            let recorded = walk(&mut layout);
            (recorded, layout.take_collected())
        };
        if let Some(collected) = collected {
            collected.deliver(&mut text);
        }
        (text, recorded)
    }

    #[test]
    fn a_page_past_the_buffer_bound_keeps_the_order_it_arrived_in() {
        // The bound keeps nothing: the page's text is the pass's own, in the order its content
        // stream states it, though the page would read column by column under the bound.
        let (text, overgrown) = laid_out(Rotation::None, |layout| {
            let _ = layout.begin_page(1, &media(), None);
            let mut drawn = 0;
            let mut row = 0u32;
            while drawn <= page_order_chars_max() {
                for (left, prefix) in [(72.0, 'l'), (332.0, 'r')] {
                    let word = format!("{prefix}{row:05}{}", "x".repeat(34));
                    drawn += word.chars().count();
                    let _ = layout.begin_word();
                    for (index, ch) in word.chars().enumerate() {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "a fixture page holds far fewer rows than an f64 states exactly"
                        )]
                        let trm = Transform::row_major(
                            1.0,
                            0.0,
                            0.0,
                            1.0,
                            left + index as f64 * 5.0,
                            760.0 - f64::from(row) * 12.0,
                        );
                        let _ = layout.output_character(&trm, 0.5, 0.0, 10.0, &ch.to_string());
                    }
                    let _ = layout.end_word();
                }
                row += 1;
            }
            layout.overgrown
        });
        assert!(overgrown, "the page says it outgrew the buffer");
        let first = text.find("l00000").expect("the left column is delivered");
        let second = text.find("r00000").expect("the right column is delivered");
        let third = text.find("l00001").expect("the second row is delivered");
        assert!(
            first < second && second < third,
            "the page keeps the order it arrived in"
        );
    }

    #[test]
    fn a_glyph_that_states_nothing_is_no_separator() {
        // A font whose map states the empty string for a glyph draws nothing for it, and the pass
        // moves its cursor past it without opening a word: it joins the word it stands in rather
        // than splitting it in two.
        let (text, words) = laid_out(Rotation::None, |layout| {
            let _ = layout.begin_page(1, &media(), None);
            let _ = layout.begin_word();
            for (index, glyph) in ["o", "", "n"].into_iter().enumerate() {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a fixture draw sits within a page"
                )]
                let x = 72.0 + index as f64 * 5.0;
                let _ = layout.output_character(
                    &Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 700.0),
                    0.5,
                    0.0,
                    10.0,
                    glyph,
                );
            }
            let _ = layout.end_word();
            layout.words.len()
        });
        assert_eq!(words, 1, "the glyph that states nothing splits none");
        assert!(
            text.ends_with("on"),
            "and it delivers no character of its own: {text:?}"
        );
    }

    #[test]
    fn a_page_of_glyphs_that_state_nothing_outgrows_the_buffer() {
        // Each draw counts against the bound whether or not its mapping states a character, so a
        // page of them cannot keep a record for every one while the bound counts nothing.
        let (text, overgrown) = laid_out(Rotation::None, |layout| {
            let _ = layout.begin_page(1, &media(), None);
            for index in 0..=page_order_chars_max() {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a fixture draw sits within a page"
                )]
                let x = (index % 600) as f64;
                let _ = layout.output_character(
                    &Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 700.0),
                    0.5,
                    0.0,
                    10.0,
                    "",
                );
            }
            layout.overgrown
        });
        assert!(overgrown, "the bound counts a draw that states nothing");
        assert!(
            text.is_empty(),
            "and the page delivers nothing, since no draw of it states a character"
        );
    }

    #[test]
    fn a_line_the_reconstruction_moved_is_broken_from_a_line_that_stopped_short_of_it() {
        // The pass breaks a line where the next word starts to the left of where the last one ended,
        // so a line that stopped short of the next one would be joined to it by a space. A
        // reconstruction knows where its lines are, so the second line is broken from the first.
        let words = vec![
            word("one", 72.0, 100.0, 10.0, 30.0),
            word("two", 200.0, 112.0, 10.0, 30.0),
        ];
        let mut text = String::new();
        write_in_order(&mut text, &words, &[vec![0], vec![1]], &page());
        assert_eq!(
            text, "one\ntwo",
            "the line that stopped short is broken from the one before it"
        );
    }

    #[test]
    fn a_paragraph_gap_inside_a_reordered_column_is_a_blank_line() {
        // The pass states a paragraph rather than a line by breaking twice: once for the move down
        // the page, once for the move back to the left. A reconstruction that broke every line once
        // would collapse a paragraph gap into a line break, which is not the shape the page has.
        let mut words = Vec::new();
        for row in 0..6 {
            // A paragraph gap between the third and fourth rows, as an ordinary page has.
            let y = 130.0 + f64::from(row) * 14.0 + if row >= 3 { 8.0 } else { 0.0 };
            for x in [72.0, 302.0] {
                words.extend(ragged_line(
                    &["a", "b", "c", "d", "e", "f"],
                    x,
                    y,
                    10.0,
                    36.0,
                    36.0,
                ));
            }
        }
        let order = layout(&words, &vec![true; words.len()], &page(), &[], false)
            .expect("a two-column page has an order");
        let mut text = String::new();
        write_in_order(&mut text, &words, &order, &page());
        assert!(
            text.contains("f\n\na"),
            "the paragraph gap is the blank line the pass states: {text:?}"
        );
    }

    #[test]
    fn a_dropped_draw_takes_the_whitespace_it_opened_with() {
        // A draw that opens with whitespace and repeats one kept before it is dropped whole: the
        // whitespace it opened with belongs to it, not to the word that stands before it.
        let (text, ()) = laid_out(Rotation::None, |layout| {
            let _ = layout.begin_page(1, &media(), None);
            let draws = [
                (30.0, "Start"),
                (72.0, "One"),
                // The same word drawn again, its shown string opening with the space before it.
                (67.0, " "),
                (72.0, "One"),
                (200.0, "Two"),
            ];
            for (x, text) in draws {
                let _ = layout.begin_word();
                let _ = layout.output_character(
                    &Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 700.0),
                    3.0,
                    0.0,
                    10.0,
                    text,
                );
                let _ = layout.end_word();
            }
        });
        assert_eq!(
            text.trim(),
            "Start One Two",
            "the dropped draw leaves no space behind it"
        );
    }

    #[test]
    fn a_line_drawn_again_opening_with_a_space_is_delivered_once() {
        // The ordinary spelling of a repeated draw: the whole line is one shown string, opening with
        // the space before its first word. That whitespace belongs to the string that opened with
        // it, so the second copy is a draw of its own and is dropped whole.
        let (text, ()) = laid_out(Rotation::None, |layout| {
            let _ = layout.begin_page(1, &media(), None);
            let mut buffer = [0; 4];
            for _ in 0..2 {
                let _ = layout.begin_word();
                for (index, glyph) in " line of text".chars().enumerate() {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "a fixture draw sits within a page"
                    )]
                    let x = 72.0 + index as f64 * 5.0;
                    let _ = layout.output_character(
                        &Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 700.0),
                        0.5,
                        0.0,
                        10.0,
                        glyph.encode_utf8(&mut buffer),
                    );
                }
                let _ = layout.end_word();
            }
        });
        assert_eq!(
            text.trim(),
            "line of text",
            "the repeated line is delivered once"
        );
    }
}
