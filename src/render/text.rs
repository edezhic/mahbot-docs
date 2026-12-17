//! How a run's case statement and super/subscript state turn its characters into drawn pieces.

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
