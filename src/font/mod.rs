//! The engine's own font layer: the parser, the shaper, the character data and the set of faces a
//! page draws with.
//!
//! Nothing of it is public. The one thing a caller draws with crosses the surface through
//! [`render`](crate::render)'s own [`Faces`](crate::render::Faces); a test that must hold a set of
//! its own, or state the faces a document embeds, reaches them through `test_support`, where the
//! accessors the surface does not expose are compiled.
//!
//! A font is a container of tables: an sfnt's directory, a collection's members, and the two
//! obfuscated forms a package stores one in. `FaceFile` opens a file and answers every face it
//! holds, and a `Face` answers what the rest of the crate asks of one — what it is called, its
//! metrics in font units, the tables shaping reads, and which glyph draws a character. What a face
//! states about its weight and its posture is [`Head`]'s: a set ranks its faces by those before it
//! parses one.
//!
//! # What a face is
//!
//! A face is one font program: its own `head`, `hhea`, `hmtx` and `maxp` whatever the outlines are,
//! plus either `glyf` and `loca` (TrueType outlines) or `CFF ` (CFF outlines). CFF2 is not read: it
//! is a different charstring format from the one [`Cff`] parses and subsets, so a face that states
//! one — a CFF2-flavoured sfnt, or a `CFF2` table inside an `OTTO` one — is refused by name.
//! A face owns the bytes it was parsed from, so nothing borrows from a caller's stack and a face can
//! be held, shared and asked long after the file was read; a table is found in the directory each
//! time it is wanted rather than held as a slice, which is why the type has no self-reference. A
//! face keeps what it parsed: its character map, its glyph metrics and its outlines. Its layout
//! tables are the one thing kept parsed on first use ([`Face::layout`]) — a paragraph shapes every
//! word of itself with one face — and they share the face's own bytes rather than copying them.
//!
//! # What "can draw the character" means
//!
//! `Face::glyph` answers the glyph that draws a character, and `None` when this face cannot draw
//! it: no character map entry, a mapping to glyph 0 (the missing glyph, which draws a box or
//! nothing), or a glyph whose outline is empty — a space is a character with an advance and no
//! outline, so it is placed by `Face::units` and never drawn. A placeholder face — one whose only
//! character map is the last-resort format 13 — draws nothing at all: every glyph it states is a
//! box, and a box is not the character the document asked for.
//!
//! # What a placeholder face is
//!
//! Format 13 maps a whole range of characters to one glyph, and the fonts that ship with it draw a
//! box for each. It is the form a system uses to say "this character exists somewhere and not here",
//! so a face that states only that map is flagged `Face::is_placeholder` and answers nothing.
//!
//! # Bounds
//!
//! Every count a font states is checked against the bytes present and against the vocabulary: the
//! file's size, the tables a face states, the glyphs it states, the faces a collection states and
//! the depth of a composite glyph's chain are all read from [`crate::vocabulary`], and a count past
//! one of them is refused with `FontError::Bound`. A font is not the crate's asset — a document
//! supplies it — so every read is bounded. The parser itself never recurses: a composite glyph's
//! chain is resolved by relaxation rather than by following it, because the containment boundary
//! catches a panic but not a stack overflow. The one recursion in this layer is the shaper's, which
//! applies a context lookup's nested lookups through [`vocabulary`]'s
//! [`shape_context_depth_max`](crate::vocabulary::RenderBounds::shape_context_depth_max) — a bounded
//! depth, because a face may state a lookup that reaches itself.

pub(crate) mod cff;
mod cmap;
mod glyf;
// The one writer of an sfnt this crate has: the program a subset embeds and the program a composite
// font is drawn with are both assembled by it.
pub(crate) mod sfnt;
mod tables;

// The OpenType layout tables and the shaper: what a face states about how a run of its glyphs is
// substituted and placed, and the glyphs one run comes out as.
mod layout;
pub(crate) mod shape;

// The faces a page may draw with: the ones the crate carries, the ones the machine installs, and
// the choice of one face for each unit of a run — the tie-break that makes the same set of faces
// draw the same picture.
mod carried;
pub(crate) mod name;
pub mod set;
mod system;

// The character data a shaper and a line breaker read, beside the parser: what a character's script
// is and which of a run's three faces draws it, how it joins and combines, which characters are
// never drawn, where a paragraph's runs stand in visual order, and where a line may break.
pub(crate) mod order;
pub(crate) mod unicode;

// `break` is a keyword, so the line-break module keeps the file's own name behind a raw identifier.
pub(crate) mod r#break;

// The faces a PDF file states for itself, and how the PDF renderer's questions about them are
// answered: the one place a `FontQuery` becomes a face, so the page view and the reading's own page
// picture answer alike. `pdf::draw` is where a composite font the file does not embed is surveyed and
// drawn one character at a time.
pub(crate) mod pdf;

use std::sync::{Arc, LazyLock, OnceLock};

use crate::vocabulary::{FONT, vocabulary};
pub(crate) use carried::{MATH_FAMILY, subset_name};
use cff::Cff;
use cmap::Mapping;
pub(crate) use glyf::Component;
use glyf::Metric;
use layout::{Bytes, Layout, Table};
pub(crate) use sfnt::FaceFile;
use tables::{i16_at, u16_at, u32_at};

/// The family a run that states no face of its own is asked for: the layout's default.
///
/// The page view asks a set for it rather than drawing in it — a set that does not hold it draws the
/// run in the ranked face for the run's script and the answer names the face that drew it — and the
/// writer's frozen width tables measure in it. One home, so the page view and the layout cannot
/// disagree about what "no face" means.
pub const DEFAULT_FAMILY: &str = "Times New Roman";

/// The family a run that states no East Asian face of its own is asked for: the layout's
/// fallback, which the page view's East Asian slot takes for the same reason.
pub const FALLBACK_EAST_ASIAN_FAMILY: &str = "MS Mincho";

/// What about a font file cannot be read, in the shape a caller prints it.
///
/// A refusal names the form it refused — `WOFF`, `CFF2`, `cmap format 2` — so a caller can say which
/// kind of font it was given rather than that something went wrong. A count past a vocabulary bound
/// names what it counted, and a malformed table names what is wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FontError {
    /// A form this parser does not read, named as a caller states it.
    Form(&'static str),
    /// A count past the bound the vocabulary states for it, and that bound.
    Bound {
        /// What was counted, as a plural a sentence can follow a number with.
        what: &'static str,
        bound: usize,
    },
    /// Bytes that do not hold what they state.
    Malformed(&'static str),
}

impl std::fmt::Display for FontError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Form(form) => write!(formatter, "{form}"),
            Self::Bound { what, bound } => write!(formatter, "more than {bound} {what}"),
            Self::Malformed(reason) => write!(formatter, "{reason}"),
        }
    }
}

impl std::error::Error for FontError {}

/// Which outlines a face draws with, and so which of the two programs a PDF states for it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outlines {
    /// `glyf` and `loca`: an sfnt under `/FontFile2`.
    TrueType,
    /// `CFF `: a bare CFF program under `/FontFile3`.
    Cff,
}

/// One glyph a font program states: a glyph of the face, or the engine's own box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    /// A glyph of the face, by its id.
    Face(u16),
    /// The box the engine draws for a character no face holds, where the face states no missing
    /// glyph of its own: the face's missing-glyph advance in its own units, which the box also takes.
    Box(u16),
}

/// Whether `glyph` — the face's missing glyph, zero — is one a page draws nothing for: a blank no
/// face maps is drawn as nothing rather than as the missing-glyph box, and counted for nothing.
pub(crate) fn blank(glyph: u16, character: char) -> bool {
    glyph == 0 && character.is_whitespace()
}

/// The engine's box for a character no face draws, in a face's own units: two rectangles — the
/// box's outer edge and the inner one its border leaves — each as `[x0, y0, x1, y1]`, the outer
/// contour clockwise and the inner one counter-clockwise so the non-zero winding rule leaves it
/// hollow. It is as wide as four fifths of `advance` and as tall as seven tenths of the em, its
/// border a twentieth of the em thick; `None` when the advance or the em leaves no room for one.
#[must_use]
pub(crate) fn box_ring(units_per_em: u16, advance: u16) -> Option<[[i32; 4]; 2]> {
    let em = i32::from(units_per_em);
    let advance = i32::from(advance);
    let (width, height, border) = (advance * 4 / 5, em * 7 / 10, (em / 25).max(1));
    let x0 = (advance - width) / 2;
    let x1 = x0 + width;
    let outer = [x0, 0, x1, height];
    let inner = [x0 + border, border, x1 - border, height - border];
    let [inner_left, inner_bottom, inner_right, inner_top] = inner;
    (inner_right > inner_left && inner_top > inner_bottom).then_some([outer, inner])
}

/// One parsed face: its tables, its metrics and its character map.
pub(crate) struct Face {
    /// The file the face is in, owned: nothing borrows from a caller's stack.
    bytes: Arc<[u8]>,
    /// The tables the face's directory states.
    tables: Vec<tables::Table>,
    /// The names the face states.
    names: tables::Names,
    /// The face's own font units to the em: what every length the face states is measured in.
    units_per_em: u16,
    /// `hhea`'s ascent and descent, in font units, or `OS/2`'s when `hhea` states zero.
    ascender: i16,
    descender: i16,
    /// `hhea`'s line gap, in font units: the room the face states between one line and the next.
    line_gap: i16,
    /// `head`'s bounding box, in font units.
    bbox: [i16; 4],
    /// `OS/2`'s cap height and x height, or what the face states instead when it has none.
    cap_height: i16,
    x_height: i16,
    /// `maxp`'s glyph count: how many glyphs the face states.
    num_glyphs: u16,
    /// Every glyph's `hmtx` entry.
    metrics: Vec<Metric>,
    /// Every glyph's start in `glyf`, one more than the glyph count of them, for a TrueType face.
    locations: Vec<u32>,
    /// The `CFF ` table, for a CFF-flavoured face.
    cff: Option<Cff>,
    /// The character map the face looks a character up in.
    cmap: Mapping,
    /// The `GSUB` table, parsed the first time a run is shaped with it and kept: a paragraph shapes
    /// every word of itself with one face, and a parse of the whole table per word is the cost of
    /// shaping rather than of drawing.
    gsub_layout: OnceLock<Option<Layout>>,
    /// The `GPOS` table, parsed and kept the same way.
    gpos_layout: OnceLock<Option<Layout>>,
}

/// Where `hhea`'s descent stands, and where its line gap stands after it: the ascent, the descent
/// and the gap are three consecutive `i16`s from byte 4.
const HHEA_DESCENT: usize = 6;

/// The vertical metrics a face is laid out with: `hhea`'s, or `OS/2`'s where `hhea` states zero,
/// because a zero ascent would collapse every line a face is measured in.
///
/// The face's line gap is answered separately ([`Face::line_gap`]), because the two families that
/// space a line take it differently: a Word line adds it, and a deck's and a workbook's do not.
fn vertical(hhea: (i16, i16), os2: Option<&tables::Os2>) -> (i16, i16) {
    let Some(os2) = os2 else {
        return hhea;
    };
    let pick = |stated: i16, typo: i16| if stated == 0 { typo } else { stated };
    (
        pick(hhea.0, os2.typo_ascender),
        pick(hhea.1, os2.typo_descender),
    )
}

/// Whether a face is bold: what `OS/2`'s selection states, or what its subfamily name says.
fn states_bold(os2: Option<&tables::Os2>, subfamily: &str) -> bool {
    os2.is_some_and(tables::Os2::bold) || subfamily.to_ascii_lowercase().contains("bold")
}

/// Whether a face is slanted: what `OS/2`'s selection, its subfamily name or `post`'s italic angle
/// states.
fn states_italic(os2: Option<&tables::Os2>, subfamily: &str, post: Option<&tables::Post>) -> bool {
    let subfamily = subfamily.to_ascii_lowercase();
    os2.is_some_and(tables::Os2::italic)
        || subfamily.contains("italic")
        || subfamily.contains("oblique")
        || post.is_some_and(|post| post.italic_angle != 0)
}

/// What a face states about itself before any of its glyphs are read: its names, how heavy and how
/// slanted it is, and the tables it states.
///
/// The choice of a face is ranked by these — the family a document or a preference list names, the
/// weight and the slant a run asks for, and whether the face states layout for a script — so a set of
/// several hundred installed files is ranked without parsing any of them: a page that draws Latin
/// text reads one face, not the directory. The glyphs, metrics and character map are `Face`'s, and
/// are parsed when a unit is first drawn with them.
pub(crate) struct Head {
    family: String,
    postscript: String,
    subfamily: String,
    os2: Option<tables::Os2>,
    post: Option<tables::Post>,
    tables: Vec<tables::Table>,
}

impl Head {
    /// What the face at `offset` in `bytes` states about itself, or what about its tables cannot be
    /// read.
    pub(crate) fn parse(bytes: &[u8], offset: usize) -> Result<Self, FontError> {
        let tables = tables::directory(bytes, offset)?;
        let find = |tag: [u8; 4]| tables::find(bytes, &tables, tag);
        let name = find(*b"name");
        let os2 = find(*b"OS/2");
        let post = find(*b"post");
        Ok(Self::from_tables(tables, name, os2, post))
    }

    /// The head of a face whose table directory is `tables`, from the tables that state its names,
    /// its weight and its posture. A caller that read the directory from a file's offsets rather
    /// than from its bytes answers the same head without the file in hand.
    fn from_tables(
        tables: Vec<tables::Table>,
        name: Option<&[u8]>,
        os2: Option<&[u8]>,
        post: Option<&[u8]>,
    ) -> Self {
        let names = name.map_or_default(tables::names);
        let family = if names.family.is_empty() {
            names.postscript.clone()
        } else {
            names.family
        };
        Self {
            family,
            postscript: names.postscript,
            subfamily: names.subfamily,
            os2: os2.map(tables::os2),
            post: post.map(tables::post),
            tables,
        }
    }

    /// The family the face states, or its PostScript name, or the empty string when it states
    /// neither.
    #[must_use]
    pub(crate) fn family(&self) -> &str {
        &self.family
    }

    /// The PostScript name the face states, or the empty string.
    #[must_use]
    pub(crate) fn postscript(&self) -> &str {
        &self.postscript
    }

    /// Whether the face is bold.
    #[must_use]
    pub(crate) fn is_bold(&self) -> bool {
        states_bold(self.os2.as_ref(), &self.subfamily)
    }

    /// Whether the face is slanted.
    #[must_use]
    pub(crate) fn is_italic(&self) -> bool {
        states_italic(self.os2.as_ref(), &self.subfamily, self.post.as_ref())
    }

    /// The tables the face's directory states.
    #[must_use]
    fn tables(&self) -> &[tables::Table] {
        &self.tables
    }

    /// Whether the face states a table `tag`.
    #[must_use]
    fn has(&self, tag: [u8; 4]) -> bool {
        self.tables.iter().any(|table| table.tag == tag)
    }
}

/// The permission a face's `OS/2` states, or [`Embedding::Installable`] when it states none: the one
/// statement of the `fsType` rule, which a produced file obeys.
fn embedding_of(os2: Option<&tables::Os2>) -> Embedding {
    let Some(os2) = os2 else {
        return Embedding::Installable;
    };
    let stated = os2.fs_type;
    if stated & NO_SUBSETTING != 0 {
        return Embedding::NoSubsetting;
    }
    if stated & BITMAP_ONLY != 0 {
        return Embedding::BitmapOnly;
    }
    match stated & LEVEL_MASK {
        LEVEL_INSTALLABLE => Embedding::Installable,
        LEVEL_PREVIEW_PRINT => Embedding::PreviewPrint,
        LEVEL_EDITABLE => Embedding::Editable,
        _ => Embedding::Restricted,
    }
}

/// What a face's `OS/2` states about embedding it: the permission a produced file must obey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Embedding {
    /// The vendor permits embedding without condition.
    Installable,
    /// The vendor forbids embedding the face at all.
    Restricted,
    /// The vendor permits embedding only to preview or print the document.
    PreviewPrint,
    /// The vendor permits embedding in a file that lets the reader edit the text.
    Editable,
    /// The vendor permits embedding the whole program and forbids a subset of it.
    NoSubsetting,
    /// The vendor permits embedding the face only as a bitmap.
    BitmapOnly,
}

/// `fsType`'s low nibble: the level of embedding the vendor states.
const LEVEL_MASK: u16 = 0x000F;
/// `fsType`'s low nibble for a face that may be embedded without condition.
const LEVEL_INSTALLABLE: u16 = 0x0000;
/// `fsType`'s low nibble for a face that may be embedded only to preview or print a document.
const LEVEL_PREVIEW_PRINT: u16 = 0x0004;
/// `fsType`'s low nibble for a face that may be embedded in an editable document.
const LEVEL_EDITABLE: u16 = 0x0008;
/// `fsType`'s bit stating that the face may not be embedded as a subset.
const NO_SUBSETTING: u16 = 0x0100;
/// `fsType`'s bit stating that the face may be embedded only as a bitmap.
const BITMAP_ONLY: u16 = 0x0200;

/// The glyph locations and the parsed `CFF ` table a face of these outlines states, or what about
/// them cannot be read.
fn face_outlines(
    outlines: Outlines,
    bytes: &[u8],
    tables: &[tables::Table],
    glyphs: u16,
    long_loca: bool,
) -> Result<(Vec<u32>, Option<Cff>), FontError> {
    match outlines {
        Outlines::TrueType => {
            let find = |tag: [u8; 4]| tables::find(bytes, tables, tag);
            let loca =
                find(*b"loca").ok_or(FontError::Malformed("the face states no `loca` table"))?;
            let glyf =
                find(*b"glyf").ok_or(FontError::Malformed("the face states no `glyf` table"))?;
            let locations = glyf::locations(loca, glyphs, long_loca);
            let depth = vocabulary().render.face_composite_depth_max;
            if !glyf::within_depth(glyf, &locations, glyphs, depth) {
                return Err(FontError::Bound {
                    what: "levels of composite glyph",
                    bound: depth,
                });
            }
            Ok((locations, None))
        }
        Outlines::Cff => {
            let Some(data) = tables::find(bytes, tables, *b"CFF ") else {
                // An sfnt whose version states CFF outlines and whose program is CFF2 states a
                // `CFF2` table instead of `CFF `, which is a different charstring format.
                return Err(if tables::find(bytes, tables, *b"CFF2").is_some() {
                    FontError::Form("CFF2")
                } else {
                    FontError::Malformed("the face states no `CFF ` table")
                });
            };
            Ok((Vec::new(), Some(Cff::parse(data)?)))
        }
    }
}

impl Face {
    /// The face the sfnt at `offset` in `bytes` states.
    pub(crate) fn parse(bytes: Arc<[u8]>, offset: usize) -> Result<Self, FontError> {
        let version =
            u32_at(&bytes, offset).ok_or(FontError::Malformed("the sfnt header is truncated"))?;
        let outlines = match version {
            sfnt::TRUETYPE | sfnt::TRUE | sfnt::TYP1 => Outlines::TrueType,
            sfnt::OTTO => Outlines::Cff,
            sfnt::CFF2 => return Err(FontError::Form("CFF2")),
            _ => return Err(FontError::Form("an sfnt this engine does not read")),
        };
        let tables = tables::directory(&bytes, offset)?;
        let find = |tag: [u8; 4]| tables::find(&bytes, &tables, tag);

        let head = find(*b"head").ok_or(FontError::Malformed("the face states no `head` table"))?;
        let hhea = find(*b"hhea").ok_or(FontError::Malformed("the face states no `hhea` table"))?;
        let maxp = find(*b"maxp").ok_or(FontError::Malformed("the face states no `maxp` table"))?;
        let hmtx = find(*b"hmtx").ok_or(FontError::Malformed("the face states no `hmtx` table"))?;

        let units_per_em =
            u16_at(head, 18).ok_or(FontError::Malformed("`head` states no units per em"))?;
        // Every metric this layer answers is a division by the em, so a face stating an em outside
        // the range the vocabulary states is refused here rather than left to each division: a face
        // stating none would divide a document's text by zero.
        let least = vocabulary().render.units_per_em_min;
        let most = vocabulary().render.units_per_em_max;
        if !(least..=most).contains(&units_per_em) {
            return Err(FontError::Malformed(
                "`head` states an em outside the range a face may state",
            ));
        }
        let long_loca =
            i16_at(head, 50).ok_or(FontError::Malformed("`head` states no loca format"))? == 1;
        let ascender = i16_at(hhea, 4).ok_or(FontError::Malformed("`hhea` states no ascent"))?;
        let descender =
            i16_at(hhea, HHEA_DESCENT).ok_or(FontError::Malformed("`hhea` states no descent"))?;
        let line_gap = i16_at(hhea, HHEA_DESCENT + 2)
            .ok_or(FontError::Malformed("`hhea` states no line gap"))?;
        let number_of_h_metrics =
            u16_at(hhea, 34).ok_or(FontError::Malformed("`hhea` states no metric count"))?;
        let num_glyphs =
            u16_at(maxp, 4).ok_or(FontError::Malformed("`maxp` states no glyph count"))?;
        let bound = vocabulary().render.face_glyphs_max;
        if usize::from(num_glyphs) > bound {
            return Err(FontError::Bound {
                what: "glyphs",
                bound,
            });
        }
        let bbox = [
            i16_at(head, 36).ok_or(FontError::Malformed("`head` states no bounding box"))?,
            i16_at(head, 38).ok_or(FontError::Malformed("`head` states no bounding box"))?,
            i16_at(head, 40).ok_or(FontError::Malformed("`head` states no bounding box"))?,
            i16_at(head, 42).ok_or(FontError::Malformed("`head` states no bounding box"))?,
        ];

        let os2 = find(*b"OS/2").map(tables::os2);
        let (ascender, descender) = vertical((ascender, descender), os2.as_ref());
        let cap_height = os2
            .as_ref()
            .and_then(|os2| os2.cap_height)
            .unwrap_or(ascender);
        let x_height = os2
            .as_ref()
            .and_then(|os2| os2.x_height)
            .unwrap_or(ascender / 2);
        let names = find(*b"name").map_or_default(tables::names);
        let cmap = match find(*b"cmap") {
            Some(table) => Mapping::parse(table)?,
            None => Mapping::absent(),
        };
        let metrics = glyf::metrics(hmtx, num_glyphs, number_of_h_metrics);

        let (locations, cff) = face_outlines(outlines, &bytes, &tables, num_glyphs, long_loca)?;

        Ok(Self {
            bytes,
            tables,
            names,
            units_per_em,
            ascender,
            descender,
            line_gap,
            bbox,
            cap_height,
            x_height,
            num_glyphs,
            metrics,
            locations,
            cff,
            cmap,
            gsub_layout: OnceLock::new(),
            gpos_layout: OnceLock::new(),
        })
    }

    /// The face the crate carries, parsed once: the writer's own face, the one a produced PDF's runs
    /// name and draw their text in first, and the face a character it cannot draw is found elsewhere
    /// for.
    ///
    /// The renderer does not choose it: a page draws in the set it is handed, which holds the crate's
    /// own face as one entry among the machine's, and reaches this accessor only as the last resort
    /// for a line's height when no face in that set can be read.
    ///
    /// # Panics
    ///
    /// The embedded font is part of this crate, so a parse that fails is a defect here, never caller
    /// input; the crate's tests parse it before any caller can.
    #[must_use]
    pub(crate) fn bundled() -> &'static Face {
        static FACE: LazyLock<Face> = LazyLock::new(|| {
            let mut faces = FaceFile::parse(&Arc::from(FONT))
                .unwrap_or_else(|reason| panic!("the bundled font: {reason}"));
            assert!(faces.len() == 1, "the bundled font states one face");
            faces.remove(0)
        });
        &FACE
    }

    /// The family the face states, or its PostScript name, or the empty string when it states
    /// neither.
    #[must_use]
    pub(crate) fn family(&self) -> &str {
        if self.names.family.is_empty() {
            self.postscript()
        } else {
            &self.names.family
        }
    }

    /// The PostScript name the face states, or the empty string.
    #[must_use]
    pub(crate) fn postscript(&self) -> &str {
        &self.names.postscript
    }

    /// The version string the face states, or the empty string.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub(crate) fn version(&self) -> &str {
        &self.names.version
    }

    #[must_use]
    pub(crate) fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    #[must_use]
    pub(crate) fn ascender(&self) -> i16 {
        self.ascender
    }

    #[must_use]
    pub(crate) fn descender(&self) -> i16 {
        self.descender
    }

    /// `hhea`'s line gap, in font units: the room the face states between one line and the next,
    /// which a Word page's line height includes and a deck's and a workbook's own spacing does not.
    #[must_use]
    pub(crate) fn line_gap(&self) -> i16 {
        self.line_gap
    }

    #[must_use]
    pub(crate) fn font_bbox(&self) -> [i16; 4] {
        self.bbox
    }

    #[must_use]
    pub(crate) fn cap_height(&self) -> i16 {
        self.cap_height
    }

    #[must_use]
    pub(crate) fn x_height(&self) -> i16 {
        self.x_height
    }

    /// Whether the face is the last-resort kind, whose every glyph is a box.
    #[must_use]
    pub(crate) fn is_placeholder(&self) -> bool {
        self.cmap.is_placeholder()
    }

    /// The glyph id that draws nothing, for a face that places a character but draws no outline for
    /// it — a space, a default ignorable. A program's glyph count is a `u16`, so no real glyph is
    /// this one.
    pub(crate) const NO_GLYPH: u16 = u16::MAX;

    /// The glyph that draws `character`, or `None` when this face cannot draw it: no mapping, glyph
    /// 0, or a glyph with no outline. A placeholder face draws nothing.
    #[must_use]
    pub(crate) fn glyph(&self, character: char) -> Option<u16> {
        if self.is_placeholder() {
            return None;
        }
        let glyph = self.mapped(character);
        (glyph != 0 && self.has_outline(glyph)).then_some(glyph)
    }

    /// The glyph the character map states for `character`, or 0 when it states none.
    ///
    /// This is the mapping alone: a character a face places but never draws — a space — is one, so a
    /// caller measuring text asks this and a caller drawing it asks `Face::glyph`.
    #[must_use]
    pub(crate) fn mapped(&self, character: char) -> u16 {
        let glyph = self.cmap.lookup(u32::from(character));
        if glyph < self.num_glyphs { glyph } else { 0 }
    }

    /// The glyph the face draws `character` with when `selector` — a variation selector — follows
    /// it, or `None` when the face states no sequence for the pair and the character's own glyph
    /// stands.
    #[must_use]
    pub(crate) fn variant(&self, character: char, selector: char) -> Option<u16> {
        let glyph = self
            .cmap
            .variant(u32::from(character), u32::from(selector))?;
        (glyph != 0 && glyph < self.num_glyphs).then_some(glyph)
    }

    /// The advance width of a glyph, in font units.
    #[must_use]
    pub(crate) fn advance(&self, glyph: u16) -> u16 {
        self.metric(glyph).0
    }

    /// A glyph's advance and left side bearing, in font units, with zeroes for a glyph the face does
    /// not describe.
    #[must_use]
    pub(crate) fn metric(&self, glyph: u16) -> (u16, i16) {
        self.metrics
            .get(usize::from(glyph))
            .map_or((0, 0), |metric| (metric.advance, metric.lsb))
    }

    /// The `GSUB` or `GPOS` table, parsed once and kept beside the face, or `None` when the face
    /// states none or what it states cannot be read.
    ///
    /// The parse is the whole table, which is what a run of any script is drawn from, so it is kept
    /// rather than repeated: [`Layout::script`] then chooses the language system of the run's script
    /// from it, which reads the script list rather than the lookups.
    #[must_use]
    pub(crate) fn layout(&self, table: Table) -> Option<&Layout> {
        let cell = match table {
            Table::Substitution => &self.gsub_layout,
            Table::Positioning => &self.gpos_layout,
        };
        cell.get_or_init(|| {
            let tag = match table {
                Table::Substitution => *b"GSUB",
                Table::Positioning => *b"GPOS",
            };
            let range = tables::range(&self.bytes, &self.tables, tag)?;
            Layout::parse(Bytes::new(Arc::clone(&self.bytes), range), table).ok()
        })
        .as_ref()
    }

    /// The `GDEF` table, or `None`.
    #[must_use]
    pub(crate) fn gdef(&self) -> Option<&[u8]> {
        self.table(*b"GDEF")
    }

    /// The bytes of the table `tag` names, or `None` when the face does not state it.
    #[must_use]
    pub(crate) fn table(&self, tag: [u8; 4]) -> Option<&[u8]> {
        tables::find(&self.bytes, &self.tables, tag)
    }

    /// What the face's vendor states about embedding it, per [`embedding_of`].
    #[must_use]
    pub(crate) fn embedding(&self) -> Embedding {
        embedding_of(self.table(*b"OS/2").map(tables::os2).as_ref())
    }

    /// The `CFF ` table, or `None` for a TrueType face.
    #[must_use]
    pub(crate) fn cff(&self) -> Option<&Cff> {
        self.cff.as_ref()
    }

    /// A glyph's outline bytes: its `glyf` record, or its charstring.
    #[must_use]
    pub(crate) fn glyph_data(&self, glyph: u16) -> &[u8] {
        if let Some(cff) = &self.cff {
            return cff.charstring(glyph);
        }
        glyf::outline(
            self.table(*b"glyf").unwrap_or_default(),
            &self.locations,
            glyph,
        )
    }

    /// The box a glyph's record states in font units — `xMin`, `yMin`, `xMax`, `yMax` — or `None`
    /// when the face states none: a `CFF ` charstring is a program with no header, and a glyph with
    /// no outline has no record. The box contains the glyph but is not guaranteed tight to it, so a
    /// layout that places something against a glyph's reach treats it as the reach a face states.
    #[must_use]
    pub(crate) fn glyph_box(&self, glyph: u16) -> Option<[i16; 4]> {
        if self.cff.is_some() {
            return None;
        }
        glyf::bounds(self.glyph_data(glyph))
    }

    /// Whether a glyph is made of other glyphs rather than of contours. A CFF glyph never is: its
    /// charstring is a program, and the composite form belongs to `glyf`.
    #[must_use]
    pub(crate) fn is_composite(&self, glyph: u16) -> bool {
        self.cff.is_none() && glyf::is_composite(self.glyph_data(glyph))
    }

    /// The components a composite glyph names, in the order it names them, less any id the face
    /// states no glyph for: a component past the face's own glyph count draws nothing, so the face
    /// states no such component rather than the caller being at fault for asking.
    #[must_use]
    pub(crate) fn components(&self, glyph: u16) -> Vec<Component> {
        if self.cff.is_some() {
            return Vec::new();
        }
        glyf::components(self.glyph_data(glyph))
            .into_iter()
            .filter(|component| component.glyph < self.num_glyphs)
            .collect()
    }

    /// The width `text` takes at `size`, one character's advance after another, with the missing
    /// glyph's advance standing in for a character the face does not map.
    ///
    /// This is the *unshaped* ruler, and the writer's tests are its only caller: a shaped width never
    /// exceeds it, because the layout's own kerning and ligatures only ever take room away. The
    /// engine's measurements are the shaper's (`font::set::Faces::measure`), never this.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn width(&self, text: &str, size: f64) -> f64 {
        let units: u64 = text
            .chars()
            .map(|character| u64::from(self.advance(self.mapped(character))))
            .sum();
        let units = f64::from(u32::try_from(units).unwrap_or(u32::MAX));
        units * size / f64::from(self.units_per_em())
    }

    /// The face's ascent at `size`: the part of the em above the baseline, which a single-line
    /// appearance centres.
    #[must_use]
    pub(crate) fn ascent(&self, size: f64) -> f64 {
        f64::from(self.ascender) * size / f64::from(self.units_per_em())
    }

    /// One line's height at `size`: `(ascender - descender) * size / units_per_em`.
    #[must_use]
    pub(crate) fn height(&self, size: f64) -> f64 {
        let em = f64::from(self.units_per_em());
        f64::from(self.ascender) * size / em - f64::from(self.descender) * size / em
    }

    /// Whether a glyph draws anything.
    pub(crate) fn has_outline(&self, glyph: u16) -> bool {
        if let Some(cff) = &self.cff {
            return cff.glyph_has_outline(glyph);
        }
        !self.glyph_data(glyph).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Embedding, Face, FaceFile, FontError, Head, embedding_of, tables};
    use crate::test_support::font::{Builder, collection, obfuscate_fntdata, obfuscate_word};
    use crate::vocabulary::vocabulary;
    use std::sync::Arc;

    use crate::test_support::font::SQUARE_OUTLINE;

    /// A composite glyph naming `target` once, with byte arguments and no scale.
    fn composite(target: u16) -> [u8; 16] {
        let mut data = [0_u8; 16];
        data[0] = 0xff;
        data[1] = 0xff;
        data[12..14].copy_from_slice(&target.to_be_bytes());
        data
    }

    /// The face a built font states.
    fn face(font: Vec<u8>) -> Face {
        let mut faces = FaceFile::parse(&Arc::from(font)).expect("the built font parses");
        assert_eq!(faces.len(), 1, "a plain sfnt states one face");
        faces.remove(0)
    }

    /// The directory record `tag` names in a built font: where it sits in the file.
    fn record(font: &[u8], tag: [u8; 4]) -> usize {
        let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
        (0..count)
            .map(|index| 12 + 16 * index)
            .find(|at| font.get(*at..at + 4) == Some(&tag[..]))
            .unwrap_or_else(|| panic!("the font states `{}`", String::from_utf8_lossy(&tag)))
    }

    /// An `OS/2` table whose only interesting field is `fsType`, at the offset the format states it.
    fn os2(fs_type: u16) -> Vec<u8> {
        let mut table = vec![0_u8; 96];
        table[8..10].copy_from_slice(&fs_type.to_be_bytes());
        table
    }

    #[test]
    fn the_embedding_permission_is_the_one_the_faces_os2_states() {
        // The rule is `fsType`'s: the low nibble is the level of embedding the vendor permits, and
        // the two bits above it are narrower than any level, so they win.
        let permission = |stated: Option<u16>| {
            embedding_of(stated.map(|stated| tables::os2(&os2(stated))).as_ref())
        };
        assert_eq!(
            permission(None),
            Embedding::Installable,
            "a face stating no `OS/2` table states no restriction"
        );
        for (stated, expected) in [
            (0x0000, Embedding::Installable),
            (0x0002, Embedding::Restricted),
            (0x0004, Embedding::PreviewPrint),
            (0x0008, Embedding::Editable),
            (0x0006, Embedding::Restricted),
            (0x000C, Embedding::Restricted),
            (0x0100, Embedding::NoSubsetting),
            (0x0200, Embedding::BitmapOnly),
            (0x0104, Embedding::NoSubsetting),
            (0x0208, Embedding::BitmapOnly),
        ] {
            assert_eq!(permission(Some(stated)), expected, "`fsType` {stated:#06x}");
        }
    }

    #[test]
    fn a_cff2_program_inside_an_otto_sfnt_is_refused_by_name() {
        // An `OTTO` sfnt states its program in a `CFF2` table rather than a `CFF ` one, and CFF2 is a
        // different charstring format: the refusal names it rather than reporting a missing table.
        let mut font = Builder::new("Cff2")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('a', 1)
            .build_cff();
        let at = record(&font, *b"CFF ");
        font[at..at + 4].copy_from_slice(b"CFF2");
        match FaceFile::parse(&Arc::from(font)) {
            Err(FontError::Form(named)) => assert_eq!(named, "CFF2"),
            Err(other) => panic!("a CFF2 program was refused as `{other}`"),
            Ok(_) => panic!("a CFF2 program parsed"),
        }
    }

    #[test]
    fn a_face_states_an_em_within_the_range_the_format_allows() {
        // OpenType states the range a face's units per em may take, and every metric the layer
        // answers is a division by it: a face outside the range is refused as malformed, and one at
        // either end of it parses.
        for em in [0, 1, 15, 16_385, u16::MAX] {
            match FaceFile::parse(&Arc::from(Builder::new("Off").units_per_em(em).build())) {
                Err(FontError::Malformed(reason)) => assert!(
                    reason.contains("em outside the range"),
                    "an em of {em} is refused as `{reason}`"
                ),
                Err(other) => panic!("an em of {em} was refused as `{other}`"),
                Ok(_) => panic!("an em of {em} parsed"),
            }
        }
        for em in [16, 1000, 16_384] {
            let face = face(Builder::new("On").units_per_em(em).build());
            assert_eq!(face.units_per_em(), em);
        }
    }

    #[test]
    fn an_sfnt_parses_and_states_its_names_metrics_and_advances() {
        let font = Builder::new("Builder Sans")
            .units_per_em(2048)
            .metrics(1500, -500, 90)
            .glyph(1, 600, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        let face = face(font);

        assert_eq!(face.family(), "Builder Sans");
        assert_eq!(face.postscript(), "BuilderSans-Regular");
        assert_eq!(face.units_per_em(), 2048);
        assert_eq!(face.ascender(), 1500);
        assert_eq!(face.descender(), -500);
        assert_eq!(face.font_bbox(), [0, -200, 1000, 1000]);
        assert_eq!(face.cap_height(), 1125);
        assert_eq!(face.x_height(), 750);
        assert!(!face.is_placeholder());
        assert!(
            face.table(*b"GSUB").is_none() && face.table(*b"GPOS").is_none(),
            "a built face states no layout table"
        );

        assert_eq!(face.glyph('A'), Some(1));
        assert_eq!(face.mapped('A'), 1);
        assert_eq!(face.advance(1), 600);
        assert_eq!(face.advance(face.mapped('A')), 600);
        assert!((face.width("AA", 100.0) - 1200.0 * 100.0 / 2048.0).abs() < 1e-9);
    }

    #[test]
    fn a_character_the_face_cannot_draw_has_no_glyph() {
        let font = Builder::new("Sparse")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .glyph(2, 250, &[])
            .map('A', 1)
            .map(' ', 2)
            .map('B', 0)
            .build();
        let face = face(font);

        assert_eq!(face.glyph('A'), Some(1));
        // A character the map does not state.
        assert_eq!(face.glyph('Z'), None);
        assert_eq!(face.mapped('Z'), 0);
        // A character the map states as the missing glyph.
        assert_eq!(face.glyph('B'), None);
        assert_eq!(face.mapped('B'), 0);
        // A character placed by an advance and drawn by nothing: a space is never a glyph to draw,
        // and its advance still measures.
        assert_eq!(face.glyph(' '), None);
        assert_eq!(face.mapped(' '), 2);
        assert_eq!(face.advance(face.mapped(' ')), 250);
        assert_eq!(face.advance(2), 250);
    }

    #[test]
    fn a_placeholder_face_draws_nothing() {
        let font = Builder::new("LastResort")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('A', 1)
            .placeholder()
            .build();
        let face = face(font);
        assert!(face.is_placeholder());
        assert_eq!(face.glyph('A'), None);
        assert_eq!(face.glyph('0'), None);
        // The last-resort map states one box for a range of characters and never the character, so
        // the glyph a character maps to is nothing at all.
        assert_eq!(face.mapped('A'), 0);
    }

    #[test]
    fn a_face_states_its_weight_and_posture() {
        // The weight and the posture are the head's: a set ranks its faces by them before it parses
        // one, so this is the answer a page's face choice reads.
        let head = |font: Vec<u8>| Head::parse(&font, 0).expect("the built font's head parses");
        let plain = head(Builder::new("Plain").build());
        assert!(!plain.is_bold() && !plain.is_italic());

        let bold = head(Builder::new("Bold").bold().build());
        assert!(bold.is_bold() && !bold.is_italic());

        let italic = head(Builder::new("Slanted").italic().build());
        assert!(!italic.is_bold() && italic.is_italic());
    }

    #[test]
    fn a_collection_answers_one_face_per_member() {
        let first = Builder::new("First Face")
            .glyph(1, 400, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        let second = Builder::new("Second Face")
            .glyph(1, 700, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        let faces = FaceFile::parse(&Arc::from(collection(vec![first, second])))
            .expect("the collection parses");
        assert_eq!(faces.len(), 2);
        assert_eq!(faces[0].family(), "First Face");
        assert_eq!(faces[1].family(), "Second Face");
        assert_eq!(faces[0].advance(1), 400);
        assert_eq!(faces[1].advance(1), 700);
    }

    #[test]
    fn a_collection_states_its_count_as_a_u32_and_its_tables_from_the_files_start() {
        // The format's own statement, which a real collection on a system follows: the member count
        // is a `u32` at byte 8, and every member's table records name where the table sits in the
        // file rather than where it sat in the member before it was copied in.
        let first = Builder::new("First Face")
            .glyph(1, 400, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        let second = Builder::new("Second Face")
            .glyph(1, 700, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        let bytes = collection(vec![first, second]);
        assert_eq!(&bytes[..4], b"ttcf");
        assert_eq!(&bytes[8..12], &2_u32.to_be_bytes());
        let faces = FaceFile::parse(&Arc::from(bytes)).expect("the collection parses");
        assert_eq!(faces.len(), 2);
        // The second member's tables are found where the file holds them, which is what makes its
        // own names and advances readable.
        assert_eq!(faces[1].family(), "Second Face");
        assert_eq!(faces[1].advance(1), 700);
    }

    #[test]
    fn an_obfuscated_font_round_trips_to_the_bytes_it_was_made_from() {
        let font = Builder::new("Hidden")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        let guid = [
            0x63, 0xB5, 0x1F, 0x81, 0xC8, 0x68, 0x11, 0xD0, 0x99, 0x9C, 0x00, 0xC0, 0x4F, 0xD6,
            0x55, 0xE1,
        ];
        let word = obfuscate_word(&font, &guid);
        assert_ne!(word.get(..32), font.get(..32), "the head is obfuscated");
        assert_eq!(word.get(32..), font.get(32..), "the rest is not");
        assert_eq!(FaceFile::deobfuscate(&word, &guid), font);

        let fntdata = obfuscate_fntdata(&font, &guid);
        assert_ne!(
            fntdata.get(32..64),
            font.get(32..64),
            "the whole program is obfuscated"
        );
        assert_eq!(FaceFile::deobfuscate_fntdata(&fntdata, &guid), font);
    }

    #[test]
    fn every_refusal_names_the_form_it_refuses() {
        let cases: [(&str, Vec<u8>); 5] = [
            ("WOFF", b"wOFF\x00\x01\x00\x00".to_vec()),
            ("WOFF2", b"wOF2\x00\x01\x00\x00".to_vec()),
            ("CFF2", vec![0x00, 0x02, 0x00, 0x00, 0, 0, 0, 0]),
            ("EOT", {
                let mut eot = vec![0_u8; 40];
                eot[0..4].copy_from_slice(&40_u32.to_le_bytes());
                eot
            }),
            ("not a font", vec![0xff; 8]),
        ];
        for (form, bytes) in cases {
            match FaceFile::parse(&Arc::from(bytes)) {
                Err(FontError::Form(named)) => assert_eq!(named, form),
                Err(other) => panic!("{form} was refused as `{other}`"),
                Ok(_) => panic!("{form} parsed"),
            }
        }
    }

    #[test]
    fn a_truncated_directory_and_a_table_past_the_file_are_refused() {
        // The version alone: no table count, so no directory.
        match FaceFile::parse(&Arc::from(vec![0x00, 0x01, 0x00, 0x00])) {
            Err(reason) => assert!(
                reason.to_string().contains("truncated"),
                "the refusal names a truncated directory: {reason}"
            ),
            Ok(_) => panic!("a header alone parsed"),
        }

        // A built font whose first record points past the end of the file.
        let mut font = Builder::new("Cut").build();
        let at = record(&font, *b"OS/2");
        font[at + 8..at + 12].copy_from_slice(&u32::MAX.to_be_bytes());
        match FaceFile::parse(&Arc::from(font)) {
            Err(reason) => assert!(
                reason.to_string().contains("past the file"),
                "the refusal names a table past its file: {reason}"
            ),
            Ok(_) => panic!("a table past the file parsed"),
        }
    }

    #[test]
    fn a_composite_chain_past_the_bound_is_refused() {
        let depth = vocabulary().render.face_composite_depth_max;
        let chain = |links: usize| {
            let mut builder = Builder::new("Chain");
            for step in 0..links {
                let glyph = u16::try_from(step + 1).unwrap_or(0);
                builder = builder.glyph(glyph, 500, &composite(glyph + 1));
            }
            let tail = u16::try_from(links + 1).unwrap_or(0);
            builder.glyph(tail, 500, &SQUARE_OUTLINE).build()
        };

        let allowed = FaceFile::parse(&Arc::from(chain(depth)));
        assert!(allowed.is_ok(), "a chain of {depth} parses");
        match FaceFile::parse(&Arc::from(chain(depth + 1))) {
            Err(FontError::Bound { bound, .. }) => assert_eq!(bound, depth),
            Err(other) => panic!("a chain past the bound was refused as `{other}`"),
            Ok(_) => panic!("a chain past the bound parsed"),
        }
    }

    #[test]
    fn a_composite_that_names_itself_is_refused_rather_than_walked() {
        let font = Builder::new("Ring").glyph(1, 500, &composite(1)).build();
        match FaceFile::parse(&Arc::from(font)) {
            Err(FontError::Bound { .. }) => {}
            Err(other) => panic!("a ring was refused as `{other}`"),
            Ok(_) => panic!("a ring parsed"),
        }
    }

    #[test]
    fn a_truncated_metric_or_location_table_answers_zeroes() {
        // `hmtx` states one metric's worth of bytes and `loca` two offsets: every glyph past them
        // has no advance and no outline, and nothing panics reading either.
        let mut font = Builder::new("Short")
            .glyph(1, 600, &SQUARE_OUTLINE)
            .glyph(2, 700, &SQUARE_OUTLINE)
            .map('A', 1)
            .build();
        for tag in [*b"hmtx", *b"loca"] {
            let at = record(&font, tag);
            font[at + 12..at + 16].copy_from_slice(&4_u32.to_be_bytes());
        }
        let face = face(font);
        assert_eq!(face.advance(1), 0, "the advance a truncated `hmtx` states");
        assert_eq!(
            face.glyph_data(1),
            &[] as &[u8],
            "the outline a truncated `loca` gives"
        );
        assert_eq!(face.glyph('A'), None);
    }

    #[test]
    fn a_cff_face_states_the_same_names_metrics_and_advances() {
        let font = Builder::new("Cff Face")
            .units_per_em(1000)
            .metrics(900, -100, 20)
            .glyph(1, 550, &SQUARE_OUTLINE)
            .map('A', 1)
            .build_cff();
        let face = face(font);
        assert_eq!(face.family(), "Cff Face");
        assert_eq!(face.ascender(), 900);
        assert_eq!(face.descender(), -100);
        assert_eq!(face.advance(1), 550);
        assert_eq!(face.glyph('A'), Some(1));
        assert!(face.cff().is_some(), "the face states a CFF table");
        assert!(!face.is_composite(1), "a charstring is never a composite");
        assert!(face.components(1).is_empty());
        assert_ne!(
            face.glyph_data(1),
            &[] as &[u8],
            "a charstring of bytes draws"
        );
    }

    #[test]
    fn the_bundled_font_parses_and_states_its_metrics() {
        let face = Face::bundled();
        assert_eq!(face.units_per_em(), 1000);
        assert_eq!(face.ascender(), 1069);
        assert_eq!(face.descender(), -293);
        assert_eq!(face.family(), "Noto Sans");
        assert_eq!(face.postscript(), "NotoSans-Regular");
        assert!(
            face.table(*b"GSUB").is_some()
                && face.table(*b"GPOS").is_some()
                && face.gdef().is_some()
        );
    }

    #[test]
    fn glyph_lookup_and_width_match_the_reference() {
        let face = Face::bundled();
        assert_eq!(face.glyph('A'), Some(36));
        assert_eq!(face.glyph('漢'), None);
        // A space is placed by its advance and drawn by nothing.
        assert_eq!(face.glyph(' '), None);
        assert_eq!(face.advance(face.mapped(' ')), 260);
        assert!((face.width("AVATAR", 24.0) - 88.68).abs() < 1e-9);
        assert!((face.height(24.0) - 32.688).abs() < 1e-9);
    }
}
