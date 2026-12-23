//! Measuring a font program: the advance a character is drawn at and the metrics a line is measured
//! by, read through the crate's own parser.
//!
//! The Word layout data is this project's own measurement of the programs that ship beside the
//! crate and of one fetched program, and the layout measurement pass that writes it reads every
//! program through here: the same parser the engine draws with, so the data is reproducible from
//! the crate's own parser and the programs it names. Nothing here is engine behaviour: no engine
//! path opens a program through it.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::font::order::Direction;
use crate::font::shape::{self, Options, Work};
use crate::font::unicode::{is_character, takes_no_room};
use crate::font::{Face, FaceFile};

/// One font program, opened by the crate's own parser, with the digest of its bytes.
pub struct Program {
    face: Face,
    sha256: String,
}

impl Program {
    /// The program at `path`.
    ///
    /// # Panics
    ///
    /// When the file cannot be read or the parser refuses it, with the path in the sentence: a
    /// measuring program is a committed input, not untrusted text.
    #[must_use]
    pub fn open(path: &Path) -> Program {
        let bytes: std::sync::Arc<[u8]> = std::fs::read(path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .into();
        let mut faces =
            FaceFile::parse(&bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(
            faces.len(),
            1,
            "{}: a measuring program states one face",
            path.display()
        );
        Program {
            face: faces.remove(0),
            sha256: format!("{:x}", Sha256::digest(bytes.as_ref())),
        }
    }

    /// The family the program states.
    #[must_use]
    pub fn family(&self) -> &str {
        self.face.family()
    }

    /// The version string the program's name table states.
    #[must_use]
    pub fn version(&self) -> &str {
        self.face.version()
    }

    /// The program's own font units to the em.
    #[must_use]
    pub fn units_per_em(&self) -> u16 {
        self.face.units_per_em()
    }

    /// `hhea`'s ascent, in font units.
    #[must_use]
    pub fn ascender(&self) -> i16 {
        self.face.ascender()
    }

    /// `hhea`'s descent, in font units, negative below the baseline.
    #[must_use]
    pub fn descender(&self) -> i16 {
        self.face.descender()
    }

    /// `hhea`'s line gap, in font units.
    #[must_use]
    pub fn line_gap(&self) -> i16 {
        self.face.line_gap()
    }

    /// Whether the program's character map states a glyph for `character`.
    #[must_use]
    pub fn draws(&self, character: char) -> bool {
        self.face.mapped(character) != 0
    }

    /// The advance of `character`'s glyph in font units, or `None` when the program states no glyph
    /// for it.
    #[must_use]
    pub fn advance(&self, character: char) -> Option<u16> {
        let glyph = self.face.mapped(character);
        (glyph != 0).then(|| self.face.advance(glyph))
    }

    /// The advance of every glyph `text` is shaped as, in font units, by cluster index.
    ///
    /// The text is shaped as Arabic, which is the one script whose advances the layout data takes
    /// from a shaper rather than from a character map: a letter's form is decided by the letters
    /// beside it. The size is the program's own units per em, so an advance is in font units.
    #[must_use]
    pub fn shaped(&self, text: &str) -> Vec<(usize, f64)> {
        let characters: Vec<char> = text.chars().collect();
        let shaped = shape::shape(
            &self.face,
            &characters,
            0..characters.len(),
            "Arabic",
            f64::from(self.face.units_per_em()),
            Options {
                kerning: false,
                ligatures: false,
                missing: false,
                direction: Direction::Rtl,
            },
            &Work::new(),
        );
        shaped
            .glyphs
            .iter()
            .map(|glyph| (glyph.cluster, glyph.advance))
            .collect()
    }

    /// The digest of the program's bytes.
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

/// Whether the supplementary table can state a width for `character`: it is a character, and it
/// takes room.
///
/// Both rules are the engine's own character data's (`font::unicode`); this is the one predicate
/// the measuring instrument reads them through.
#[must_use]
pub fn measurable(character: char) -> bool {
    is_character(character) && !takes_no_room(character)
}
