//! How a run's text is drawn: its case statement, its super/subscript state, its prefix advances,
//! its word breaking, and how a line is aligned in its column.

use super::page;
use crate::writing::page::FIT;

/// The fraction of its stated size a superscript or subscript run is drawn at.
pub(crate) const SUPERSCRIPT_SCALE: f64 = 0.65;

/// How far below the line's baseline a subscript drops, as a fraction of the run's own size.
pub(crate) const SUBSCRIPT_DROP: f64 = 0.15;

/// The size a small-caps lowercase letter is drawn at, as a fraction of the run's own size.
pub(crate) const SMALL_CAPS_SCALE: f64 = 0.8;

/// How far above the line's baseline a superscript stands, as a fraction of the run's own size.
pub(crate) const SUPERSCRIPT_RISE: f64 = 0.3;

/// One piece of a run's text as its case statement draws it: its drawn characters, its size
/// relative to the run's stated size, the source it reports, and each source character's boundary
/// in it.
pub(crate) struct Piece {
    /// The characters drawn.
    pub(crate) text: String,
    /// The size relative to the run's stated size.
    pub(crate) scale: f64,
    /// The source characters the line reports, when they differ from what is drawn.
    pub(crate) reported: Option<String>,
    /// The drawn character boundary for each source character's boundary, counted from the start.
    pub(crate) boundaries: Vec<usize>,
}

/// One piece of a run's text as a caller reads it, borrowed rather than owned.
pub(crate) struct PieceView<'a> {
    /// The characters drawn.
    pub(crate) text: &'a str,
    /// The size relative to the run's stated size.
    pub(crate) scale: f64,
    /// The source characters the line reports, when they differ from what is drawn.
    pub(crate) reported: Option<&'a str>,
}

/// The pieces of a run's text as its case statement draws them: borrowed when it maps no case.
pub(crate) enum Rendered<'a> {
    /// The text drawn as written, with no transformation.
    Plain(&'a str),
    /// The pieces a stated case splits the text into.
    Pieces(Vec<Piece>),
}

/// A run's case statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Case {
    None,
    All,
    Small,
}

impl Case {
    /// The case a run stating `caps` and `small_caps` draws in: capitals take precedence.
    pub(crate) fn of(caps: bool, small_caps: bool) -> Self {
        if caps {
            Self::All
        } else if small_caps {
            Self::Small
        } else {
            Self::None
        }
    }

    /// The pieces `text` is drawn as in this case statement.
    pub(crate) fn render(self, text: &str) -> Rendered<'_> {
        match self {
            Self::None => Rendered::Plain(text),
            Self::All => {
                let (upper, boundaries) = upper_boundaries(text);
                Rendered::Pieces(vec![Piece {
                    text: upper,
                    scale: 1.0,
                    reported: Some(text.to_owned()),
                    boundaries,
                }])
            }
            Self::Small => {
                let mut pieces = Vec::new();
                let mut source = String::new();
                let mut small: Option<bool> = None;
                for character in text.chars() {
                    let lower = character.is_lowercase();
                    if small.is_some_and(|state| state != lower) && !source.is_empty() {
                        push_small_caps(&mut pieces, &source, small.unwrap_or(false));
                        source.clear();
                    }
                    small = Some(lower);
                    source.push(character);
                }
                if !source.is_empty() {
                    push_small_caps(&mut pieces, &source, small.unwrap_or(false));
                }
                Rendered::Pieces(pieces)
            }
        }
    }
}

impl Rendered<'_> {
    /// The pieces it holds, borrowed from where they stand.
    pub(crate) fn views(&self) -> Views<'_> {
        match self {
            Self::Plain(text) => Views::Plain(std::iter::once(PieceView {
                text,
                scale: 1.0,
                reported: None,
            })),
            Self::Pieces(pieces) => Views::Pieces(pieces.iter()),
        }
    }

    /// The pieces it holds, owning a plain run as one untransformed piece.
    pub(crate) fn into_pieces(self) -> Vec<Piece> {
        match self {
            Self::Plain(text) => {
                let count = text.chars().count();
                vec![Piece {
                    text: text.to_owned(),
                    scale: 1.0,
                    reported: None,
                    boundaries: (0..=count).collect(),
                }]
            }
            Self::Pieces(pieces) => pieces,
        }
    }
}

/// An iterator over a run's rendered pieces.
pub(crate) enum Views<'a> {
    /// One plain piece.
    Plain(std::iter::Once<PieceView<'a>>),
    /// The pieces a stated case splits the text into.
    Pieces(std::slice::Iter<'a, Piece>),
}

impl<'a> Iterator for Views<'a> {
    type Item = PieceView<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Plain(once) => once.next(),
            Self::Pieces(pieces) => pieces.next().map(|piece| PieceView {
                text: &piece.text,
                scale: piece.scale,
                reported: piece.reported.as_deref(),
            }),
        }
    }
}

/// `text` in its uppercase form and, for each source character's boundary, the boundary it reaches
/// in that form.
fn upper_boundaries(text: &str) -> (String, Vec<usize>) {
    let mut upper = String::new();
    let mut boundaries = vec![0];
    let mut count = 0usize;
    for character in text.chars() {
        for drawn in character.to_uppercase() {
            upper.push(drawn);
            count += 1;
        }
        boundaries.push(count);
    }
    (upper, boundaries)
}

/// Where a line stands across its column, in the paragraph's own direction.
#[derive(Clone, Copy)]
pub(crate) enum Place {
    /// At the paragraph's start edge.
    Start,
    /// Centred between the edges.
    Middle,
    /// At the paragraph's end edge.
    End,
}

/// The offset of a line inside its column, given the `slack` between the line's end and the
/// column's end, mirrored when the paragraph runs right to left.
pub(crate) fn alignment_offset(place: Place, slack: f64, right_to_left: bool) -> f64 {
    let signed = if right_to_left { -slack } else { slack };
    match place {
        Place::Start => 0.0,
        Place::Middle => signed / 2.0,
        Place::End => signed,
    }
}

/// The advance of each prefix of `source` across its rendered `pieces`, each piece's prefix
/// advances answered by `measure` and its boundaries mapping source characters to drawn ones.
pub(crate) fn piece_prefixes(
    source: &str,
    pieces: &[Piece],
    mut measure: impl FnMut(&Piece) -> Vec<f64>,
) -> Vec<f64> {
    let count = source.chars().count();
    let mut widths = vec![0.0; count + 1];
    let mut offset = 0.0;
    let mut consumed = 0usize;
    for piece in pieces {
        let measured = measure(piece);
        let local = piece.boundaries.len().saturating_sub(1);
        for (k, boundary) in piece.boundaries.iter().enumerate() {
            if consumed + k <= count {
                widths[consumed + k] = offset
                    + measured
                        .get(*boundary)
                        .copied()
                        .unwrap_or_else(|| measured.last().copied().unwrap_or(0.0));
            }
        }
        offset += measured.last().copied().unwrap_or(0.0);
        consumed += local;
    }
    widths
}

/// A word's whole advance, the x it starts at on its line, its prefix advances when the arm
/// measured them, and how many leading spaces the arm measures before it.
pub(crate) struct Measured {
    pub(crate) base: f64,
    pub(crate) whole: f64,
    pub(crate) widths: Option<Vec<f64>>,
    pub(crate) leading: usize,
}

/// One column's horizontal bounds, and the placement rule first layout and a column reflow share:
/// a stretch that does not fit opens a new line at the left edge, and one wider than the column is
/// clipped to it.
#[derive(Clone, Copy)]
pub(crate) struct Column {
    pub(crate) left: f64,
    pub(crate) right: f64,
}

/// Where a stretch of text lands in a column: its left edge and whether it opened a new line.
pub(crate) struct Placement {
    pub(crate) x: f64,
    pub(crate) new_line: bool,
}

impl Column {
    /// Whether a stretch `width` points wide starting at `start` fits on the line.
    pub(crate) fn fits(&self, start: f64, width: f64) -> bool {
        start + width <= self.right + FIT
    }

    /// Place a stretch `width` points wide starting at `start` on a line holding `empty` nothing.
    pub(crate) fn place(&self, start: f64, width: f64, empty: bool) -> Placement {
        if !empty && !self.fits(start, width) {
            Placement {
                x: self.left,
                new_line: true,
            }
        } else {
            Placement {
                x: start,
                new_line: false,
            }
        }
    }

    /// The clip a stretch `width` points wide takes in this column, keeping one it already carries.
    pub(crate) fn clip(&self, width: f64, existing: Option<(f64, f64)>) -> Option<(f64, f64)> {
        if existing.is_some() || width > self.right - self.left + FIT {
            Some((self.left, self.right))
        } else {
            None
        }
    }
}

/// One arm's policy around breaking a word across lines: how it displays and measures the word,
/// where each piece is placed, and what it does when the word is wider than an empty line.
pub(crate) trait WordBreak {
    /// The word's text as the arm displays it, soft hyphens dropped.
    fn displayed(&self, rest: &str, has_soft: bool) -> String;
    /// The word's whole advance and prefix advances, and where it starts on the line.
    fn measured(&mut self, rest: &str, displayed: &str, has_soft: bool) -> Measured;
    /// The prefix advances when [`WordBreak::measured`] answered no widths.
    fn prefix_widths(&mut self, rest: &str, displayed: &str, has_soft: bool) -> Vec<f64>;
    /// The column the word is laid out in.
    fn column(&self) -> Column;
    /// Whether ideographs provide break opportunities.
    fn ideographs(&self) -> bool;
    /// The width of a drawn soft hyphen, when the word states one.
    fn hyphen(&self, has_soft: bool) -> f64;
    /// Place `text` `width` points wide at `x`, clipped when `clip` is set. `soft_break` is true
    /// when the text ends with a hyphen inserted at a soft-hyphen break.
    fn place(&mut self, x: f64, width: f64, text: &str, clip: Option<(f64, f64)>, soft_break: bool);
    /// Whether the line holds nothing yet.
    fn line_empty(&self) -> bool;
    /// Move the word's rest to the next line, clearing the space before it.
    fn next_line(&mut self);
    /// Note that the script of `characters` has no word boundaries this engine can find.
    fn unsegmented(&mut self, characters: &[char]);
    /// The cut prefix as the arm draws it.
    fn cut(&self, prefix: &str) -> String;
}

/// Break `word` across lines under `policy`, answering where its last piece ends.
pub(crate) fn break_word(policy: &mut impl WordBreak, word: &str) -> f64 {
    let mut rest = word;
    loop {
        let has_soft = rest.contains('\u{AD}');
        let displayed = policy.displayed(rest, has_soft);
        let measured = policy.measured(rest, &displayed, has_soft);
        let column = policy.column();
        let empty = policy.line_empty();
        if column.fits(measured.base, measured.whole) {
            let placed = column.place(measured.base, measured.whole, empty);
            policy.place(placed.x, measured.whole, &displayed, None, false);
            return placed.x + measured.whole;
        }
        let widths = measured
            .widths
            .unwrap_or_else(|| policy.prefix_widths(rest, &displayed, has_soft));
        let breaks = page::WordBreaks::new(rest, policy.ideographs());
        let hyphen = policy.hyphen(has_soft);
        let room = column.right + FIT - measured.base;
        if let Some((at, width)) = breaks.fit(&widths, measured.leading, hyphen, room, |width| {
            column.fits(measured.base, width)
        }) {
            let prefix = policy.cut(&breaks.prefix(at));
            let soft_break = breaks.soft_hyphen_at(at);
            let placed = column.place(measured.base, width, empty);
            policy.place(placed.x, width, &prefix, None, soft_break);
            policy.next_line();
            rest = &rest[breaks.bytes(at)..];
            continue;
        }
        if !empty {
            policy.next_line();
            continue;
        }
        policy.unsegmented(&breaks.characters);
        let placed = column.place(measured.base, measured.whole, true);
        policy.place(
            placed.x,
            measured.whole,
            &displayed,
            Some((column.left, column.right)),
            false,
        );
        return placed.x + measured.whole;
    }
}

/// Add one small-caps piece holding `source` to `pieces`.
fn push_small_caps(pieces: &mut Vec<Piece>, source: &str, lower: bool) {
    let (text, boundaries) = if lower {
        upper_boundaries(source)
    } else {
        let count = source.chars().count();
        (source.to_owned(), (0..=count).collect())
    };
    pieces.push(Piece {
        text,
        scale: if lower { SMALL_CAPS_SCALE } else { 1.0 },
        reported: Some(source.to_owned()),
        boundaries,
    });
}
