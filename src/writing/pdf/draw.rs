//! What the three drawing actions share: the faces a call's text is drawn in and the subset each one
//! embeds, the runs those subsets' glyphs are written as, the resource dictionary a page names a font
//! or a picture in, the content stream appended after the page's own, and the values a request states
//! in a PDF's own units.
//!
//! # The faces a call draws in
//!
//! A call shapes its text in [`set::Faces::writer`], whose doc states which faces it holds and why a
//! Latin call's bytes are unchanged. The engine's own face is the one its runs name: every character
//! it can draw is drawn in it, and a character it cannot draw is drawn from a face the machine
//! installs.
//! [`shape`] is that call, and [`embed_runs`] embeds one subset per face the shaped text used, of
//! exactly the glyphs its segments name. A face whose licence forbids embedding it is not embedded
//! and its text is not drawn, and the answer names the licence; a face that cannot be read, or whose
//! glyphs do not fit a subset, is named the same way. A character no available face can draw is
//! drawn as the face's missing glyph — the box an editor shows, at the missing glyph's advance, the
//! engine's own box where the face states no outline for it — and the call names it through
//! [`Unsupported`], so the picture and the answer agree. A blank no face maps draws nothing.
//!
//! [`measure`] asks the same question of the same run, so every width a call lays its marks out by —
//! the off-page test, a field's fit and alignment, a created document's line breaks — is the advance
//! of the glyphs that are drawn rather than the engine's own face's advance for the same characters.
//!
//! # The runs a line is written as
//!
//! [`line`] writes one positioned run per stretch of glyphs that continue each other — the advances
//! the shaper answered decide where each run starts — and [`placed`] states one run: the font it is
//! drawn with, the size, the text matrix that places its first glyph, and its codes. A glyph the
//! shaper offset from the pen, and every glyph of a right-to-left stretch, starts a run of its own,
//! because a `Tj` draws its glyphs one after another along the text line and can only advance to the
//! right.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;

use lopdf::{Dictionary, Object, ObjectId, Stream};

use super::graph::{self, Document};
use serde_json::Value;

use super::font::{Face, Outlines, Subset};
use super::page;
use crate::font::Embedding;
use crate::font::order;
use crate::font::set;
use crate::operation::Failure;
use crate::support::one_line;
use crate::vocabulary::{self, vocabulary};
use crate::writing::js_number;

/// The margin a page gets: a streaming layout starts and ends its text column at it,
/// and a default placement is inset by it, kept to a quarter of a small page by [`inset`].
pub(super) const MARGIN: f64 = 56.0;

/// The name a placed picture's XObject is given before it is made unique on its page.
pub(super) const IMAGE_BASE: &str = "Image";

/// The name a flattened widget's appearance is given before it is made unique on its page.
pub(super) const FLATTEN_BASE: &str = "FlatWidget";

/// How far a glyph may stand from where the run's own advances put it and still be drawn by the same
/// `Tj`, in points: a thousandth of a point is below what any reader shows and above what the
/// shaper's arithmetic drifts by.
const FIT: f64 = 0.001;

/// The code points pdf-lib's own text pipeline rewrites before the font is consulted: a note about a
/// glyph does not name a loss the pipeline itself performed.
pub(super) const LAYOUT_CODE_POINTS: [u32; 7] = [0x09, 0x0a, 0x0c, 0x0d, 0x85, 0x2028, 0x2029];

/// The value pdf-lib's own text pipeline hands its line splitter: a tab, the next-line character
/// and the two Unicode line separators become four spaces, and a backspace and a vertical tab are
/// removed.
pub(super) fn clean(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\t' | '\u{85}' | '\u{2028}' | '\u{2029}' => cleaned.push_str("    "),
            '\u{08}' | '\u{0B}' => {}
            other => cleaned.push(other),
        }
    }
    cleaned
}

/// The lines pdf-lib's own text pipeline draws for a value: the cleaned value, split on its line
/// breaks.
pub(super) fn lines_of(text: &str) -> Vec<String> {
    clean(text)
        .split(['\n', '\u{0C}', '\r'])
        .map(str::to_string)
        .collect()
}

/// A number as the reference spells one in a content stream: the magnitude's own digits in place of
/// the exponent form JavaScript's `String()` prints, which the reference expands by rescaling —
/// `6.123233995736766e-17` becomes `0.00000000000000006123233995736767` — and the same expansion
/// for a magnitude at or above `1e21`. Everything else is `String()`.
pub(crate) fn number(value: f64) -> String {
    let text = js_number(value);
    let Some((_, exponent)) = text.split_once('e') else {
        return text;
    };
    let Ok(exponent) = exponent.parse::<i32>() else {
        return text;
    };
    if exponent < 0 {
        // The reference moves the point right by one less than the exponent and spells the rescaled
        // number's digits after that many zeros, so the digits are the rescaled value's own.
        let magnitude = usize::try_from(exponent.unsigned_abs()).unwrap_or(0);
        let scaled = value.abs() * 10_f64.powi(-(exponent + 1));
        let digits = js_number(scaled);
        let digits = digits.strip_prefix("0.").unwrap_or(&digits);
        let zeros = "0".repeat(magnitude.saturating_sub(1));
        let sign = if value < 0.0 { "-0." } else { "0." };
        return format!("{sign}{zeros}{digits}");
    }
    if exponent > 20 {
        let zeros = exponent - 20;
        let scaled = value / 10_f64.powi(zeros);
        return format!(
            "{}{}",
            js_number(scaled),
            "0".repeat(usize::try_from(zeros).unwrap_or(0))
        );
    }
    text
}

/// The characters a call cannot draw, once each: in the order the runs met them, and in code-point
/// order within one run.
#[derive(Default)]
pub(super) struct Unsupported {
    listed: Vec<char>,
    seen: HashSet<char>,
}

impl Unsupported {
    /// Note the characters `drawn` could not draw, in their own order. A code point pdf-lib's
    /// pipeline rewrites before the font is consulted is not reported: it is the pipeline that lost
    /// it, not a face.
    pub(super) fn note(&mut self, drawn: &set::Drawn) {
        for character in &drawn.undrawn {
            if LAYOUT_CODE_POINTS.contains(&u32::from(*character)) {
                continue;
            }
            if self.seen.insert(*character) {
                self.listed.push(*character);
            }
        }
    }

    /// The list the answer carries: one entry per character.
    pub(super) fn into_strings(self) -> Vec<String> {
        self.listed.into_iter().map(String::from).collect()
    }
}

/// The glyphs a shaped run is drawn as, as the two-byte codes the subset carries them under: the
/// CID a glyph was given, and CID 0 — the font's own missing glyph — for one the subset does not
/// hold.
pub(crate) fn encode_codes(codes: &[u16]) -> String {
    let mut encoded = String::with_capacity(codes.len() * 4);
    for code in codes {
        let _ = write!(encoded, "{code:04X}");
    }
    encoded
}

// ── the runs a call's text is drawn as ─────────────────────────────────────────────────────────

/// The run a call's text asks the writer's set for: the engine's own face named for the Latin slot,
/// no weight or slant, the direction its first strong character states, and no optional layout.
///
/// The engine's own face is named for the Latin slot, so every character it can draw is drawn in it
/// ([`set::Faces::writer`]'s doc states why a Latin call's bytes are unchanged); a character it
/// cannot draw is drawn from a face that set holds behind it. The run
/// states no kerning and no ligatures because a produced PDF has never applied either, and the
/// reference's own measurement applies neither, so a character's advance is the one the face's
/// `hmtx` states.
///
/// One place builds this run, so a width a call measures with and the glyphs it draws are the same
/// question asked once: a character the engine's own face cannot draw is measured in the face that
/// draws it, not at the missing glyph's advance in the face that cannot.
fn run<'a>(text: &'a str, named: &'a set::Named) -> set::Run<'a> {
    let characters: Vec<char> = text.chars().collect();
    set::Run {
        text,
        named,
        bold: false,
        italic: false,
        direction: order::base(&characters, None),
        kerning: false,
        ligatures: false,
        letter_spacing_pt: 0.0,
        missing: false,
    }
}

/// The face names a call's run states: the engine's own face for the Latin slot, and nothing else.
fn writer_named() -> set::Named {
    set::Named {
        latin: Some(Face::bundled().family().to_owned()),
        ..set::Named::default()
    }
}

/// The glyphs `text` is drawn as at `size`, in the faces the writer draws with.
pub(crate) fn shape(faces: &set::Faces, text: &str, size: f64) -> set::Drawn {
    let named = writer_named();
    faces.draw(&run(text, &named), size)
}

/// The width `text` is drawn at in `faces`, at `size`: the shaped result's own advance.
///
/// A call that asks how wide a mark is asks it of the faces that will draw it, so a Chinese mark is
/// measured at the CJK face's advance rather than at the missing glyph's advance in the engine's own
/// face — the two differ by two fifths of an em, which is enough to move a line break, an alignment
/// or a fit. A produced PDF's line breaks and pagination rest on this width, so it is measured whole:
/// the writer's page has no face-choice bound to spend.
pub(crate) fn measure(faces: &set::Faces, text: &str, size: f64) -> f64 {
    let named = writer_named();
    faces.measure(&run(text, &named), size)
}

/// The runs one stretch of a drawn line is written as: where each run starts, from the stretch's own
/// origin, and the glyphs one `Tj` carries.
///
/// A glyph continues the run when it stands where the run's own advances put it, because a `Tj` draws
/// its glyphs one after another along the text line. A glyph the shaper offset — a mark over its
/// base, which the face's anchor places rather than the pen — starts a run of its own, and so does
/// every glyph of a right-to-left stretch, whose glyphs are answered in logical order and placed to
/// the left of each other while a `Tj` can only advance to the right.
///
/// A blank no face maps draws nothing, never a box: its glyph is the face's missing glyph, which is
/// not written at all. The text after it stands where the shaper put it, so no run continues over
/// the blank.
pub(crate) fn runs(
    segment: &set::Segment,
    face: &Face,
    subset: &Subset,
    size: f64,
    characters: &[char],
) -> Vec<((f64, f64), Vec<u16>)> {
    let units = f64::from(face.units_per_em());
    let mut runs: Vec<((f64, f64), Vec<u16>)> = Vec::new();
    let mut pen: Option<(f64, f64)> = None;
    for glyph in &segment.glyphs {
        // A blank the face does not map is drawn as nothing rather than as the missing glyph's
        // box, and the pen it leaves is not one the glyph after it continues from.
        let character = characters.get(glyph.cluster).copied();
        if character.is_some_and(|character| crate::font::blank(glyph.id, character)) {
            pen = None;
            continue;
        }
        let continues = pen
            .is_some_and(|(x, y)| (x - glyph.x_pt).abs() <= FIT && (y - glyph.y_pt).abs() <= FIT);
        let code = subset.code_for(glyph.id, character);
        match runs.last_mut() {
            Some((_, codes)) if continues => codes.push(code),
            _ => runs.push(((glyph.x_pt, glyph.y_pt), vec![code])),
        }
        pen = Some((
            glyph.x_pt + f64::from(face.advance(glyph.id)) * size / units,
            glyph.y_pt,
        ));
    }
    runs
}

/// One positioned run: the font it is drawn with, the size, where its first glyph stands on the page,
/// the turn the run is drawn at, and the two-byte codes it draws.
pub(crate) fn placed(
    content: &mut String,
    font: &str,
    size: f64,
    origin: (f64, f64),
    rotate: f64,
    codes: &str,
) {
    let radians = rotate.to_radians();
    let (cos, sin) = (radians.cos(), radians.sin());
    let _ = write!(
        content,
        " /{font} {} Tf {} {} {} {} {} {} Tm <{codes}> Tj",
        number(size),
        number(cos),
        number(sin),
        number(-sin),
        number(cos),
        number(origin.0),
        number(origin.1),
    );
}

/// One face a call's text was drawn in, and what the file embeds for it.
pub(crate) struct Embedded {
    /// The name the face is drawn by, as the face states it: the base of the subset's tagged name,
    /// and what [`resource_key`] derives the resource name a page or an appearance stream states
    /// from.
    pub(crate) base: String,
    /// The object the subset is embedded as.
    pub(crate) id: ObjectId,
    /// The subset, for the two-byte codes its glyphs are drawn with.
    pub(crate) subset: Subset,
}

/// The faces a call's text was drawn in, and the notes their licences raise.
pub(crate) struct EmbeddedFonts {
    /// The faces embedded, by the face's index in the set.
    pub(crate) fonts: BTreeMap<usize, Embedded>,
    /// One note per face whose licence forbids embedding it, in first-use order.
    pub(crate) notes: Vec<String>,
}

/// Where a point `(x, y)` from a mark's own origin stands on the page, for a mark turned by `rotate`
/// about its anchor.
pub(crate) fn turned(origin: (f64, f64), rotate: f64, x: f64, y: f64) -> (f64, f64) {
    let radians = rotate.to_radians();
    let (cos, sin) = (radians.cos(), radians.sin());
    (origin.0 + x * cos - y * sin, origin.1 + x * sin + y * cos)
}

/// Write one drawn line from `origin`: one positioned run per stretch of glyphs that continue each
/// other, in the faces the line's segments name, and one empty run where the line drew nothing — a
/// line of no characters is still a run at the line's own place, which is what a reading of the
/// produced file states.
///
/// `keys` names each face as the page or the appearance stream the line is drawn on names it, and
/// `fonts` says what each is embedded as.
#[expect(
    clippy::too_many_arguments,
    reason = "one line's runs: the stream, what each face is embedded as and named, the set, the \
              text, the shaped line, where it starts, its size and its turn"
)]
pub(crate) fn line(
    content: &mut String,
    fonts: &BTreeMap<usize, Embedded>,
    keys: &BTreeMap<usize, String>,
    faces: &set::Faces,
    text: &str,
    drawn: &set::Drawn,
    origin: (f64, f64),
    size: f64,
    rotate: f64,
) {
    let characters: Vec<char> = text.chars().collect();
    let mut wrote = false;
    for segment in &drawn.segments {
        let (Some(embedded), Some(key), Ok(face)) = (
            fonts.get(&segment.face),
            keys.get(&segment.face),
            faces.face(segment.face),
        ) else {
            continue;
        };
        for ((dx, dy), codes) in runs(segment, &face, &embedded.subset, size, &characters) {
            placed(
                content,
                key,
                size,
                turned(origin, rotate, dx, dy),
                rotate,
                &encode_codes(&codes),
            );
            wrote = true;
        }
    }
    if !wrote && let Some(key) = keys.values().next() {
        placed(content, key, size, origin, rotate, "");
    }
}

/// Embed every face `runs` draws in, keyed by the face's index in `faces`, together with the engine's
/// own face whatever the runs drew in it.
///
/// Each face carries one subset of exactly the glyphs its own segments name, in the order the call
/// met them, with the character each glyph stands for for the subset's `/ToUnicode` map: a face a
/// call did not draw in carries no glyph, and a glyph a call did not draw is not carried. The
/// engine's own face is embedded even when no run named it, whatever the text states: a line of no
/// characters is still a run, and a page that draws one names the face it is drawn in.
///
/// A face's vendor may forbid embedding it, or permit only a preview, a subset or a bitmap: such a
/// face is not embedded, its text is not drawn, and the answer says which permission it was. A face
/// that forbids only a subset is treated the same way — this writer embeds subsets and has no path
/// for a whole program — and named as forbidding a subset. A face that cannot be read at all, or
/// whose glyphs do not fit a subset's own ids, is named the same way and with the same mark: the
/// page view raises the same condition, and a call's answer names it rather than losing the text in
/// silence. Each face is named once, whatever number of pages or lines drew in it, because the loop
/// states one entry per face however many runs named it.
pub(crate) fn embed_runs<'a>(
    document: &mut Document,
    faces: &set::Faces,
    runs: impl IntoIterator<Item = (&'a set::Drawn, &'a str)>,
) -> EmbeddedFonts {
    let mut wanted: BTreeMap<usize, Vec<(u16, Option<String>)>> = BTreeMap::new();
    // The order the call first drew in each face, which is the order its notes are printed in.
    let mut order: Vec<usize> = Vec::new();
    let bundled = faces.carried_index(Face::bundled().family());
    if let Some(index) = bundled {
        wanted.insert(index, Vec::new());
        order.push(index);
    }
    for (drawn, text) in runs {
        for (face, id, cluster) in drawn.glyphs(text) {
            if !wanted.contains_key(&face) {
                order.push(face);
            }
            wanted.entry(face).or_default().push((id, cluster));
        }
    }
    let mut fonts = BTreeMap::new();
    let mut notes = Vec::new();
    for index in order {
        let Some(glyphs) = wanted.remove(&index) else {
            continue;
        };
        let face = match faces.face(index) {
            Ok(face) => face,
            // A face the set holds and the parser cannot read draws nothing: the answer names it and
            // what about it cannot be read, as the page view names the same condition.
            Err(error) => {
                notes.push(vocabulary().marks.format(
                    "write_face_unembedded",
                    &[
                        ("face", &one_line(faces.name(index).to_string())),
                        ("reason", &one_line(error.to_string())),
                    ],
                ));
                continue;
            }
        };
        let refusal = match face.embedding() {
            Embedding::Installable | Embedding::Editable => None,
            Embedding::Restricted => Some("write_face_restricted"),
            Embedding::PreviewPrint => Some("write_face_preview"),
            Embedding::NoSubsetting => Some("write_face_no_subset"),
            Embedding::BitmapOnly => Some("write_face_bitmap_only"),
        };
        if let Some(mark) = refusal {
            notes.push(
                vocabulary()
                    .marks
                    .format(mark, &[("face", &one_line(face.family().to_string()))]),
            );
            continue;
        }
        let subset = match face.subset_glyphs(&glyphs) {
            Ok(subset) => subset,
            // A face whose glyphs do not fit a subset's own ids is embedded by nothing, as a face
            // that cannot be read is: no CID can address it. Its text is not drawn, and the answer
            // names the face rather than dropping it in silence.
            Err(error) => {
                notes.push(vocabulary().marks.format(
                    "write_face_unembedded",
                    &[
                        ("face", &one_line(faces.name(index).to_string())),
                        ("reason", &one_line(error.to_string())),
                    ],
                ));
                continue;
            }
        };
        let postscript = face.postscript();
        let base = if postscript.is_empty() {
            "Font".to_string()
        } else {
            postscript.to_string()
        };
        let id = embed_font(document, &subset, &face, &base);
        // Every face the call draws in except the engine's own is named, so the answer says which
        // face drew the text it produced: the engine's own face is what a caller expects, and a face
        // the set supplied for a script the engine's own cannot draw is what a reader has to be told
        // about.
        if Some(index) != bundled {
            notes.push(vocabulary().marks.format(
                "write_face_drawn",
                &[("face", &one_line(faces.name(index).to_string()))],
            ));
        }
        fonts.insert(index, Embedded { base, id, subset });
    }
    // One list, one bound: a call's text may be written in more faces than a report should print,
    // and the rest is a count rather than a line each.
    let max = vocabulary().render.report_names_max;
    if notes.len() > max {
        let rest = notes.len() - max;
        notes.truncate(max);
        notes.push(vocabulary().marks.format(
            "write_faces_more",
            &[
                ("count", &rest.to_string()),
                ("s", crate::support::plural(rest)),
            ],
        ));
    }
    EmbeddedFonts { fonts, notes }
}

/// `data` as the zlib stream a `/FlateDecode` entry reads.
fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(data)
        .expect("writing to memory cannot fail");
    encoder.finish().expect("writing to memory cannot fail")
}

/// A stream object carrying `data`, compressed. The model decodes it before anything reads it, so
/// compression is spelling rather than meaning.
pub(crate) fn stream(document: &mut Document, mut dict: Dictionary, data: &[u8]) -> ObjectId {
    let compressed = deflate(data);
    graph::set(&mut dict, "Filter", Object::Name(b"FlateDecode".to_vec()));
    document.add_object(Stream::new(dict, compressed))
}

/// A name object.
pub(crate) fn name(value: &str) -> Object {
    Object::Name(value.as_bytes().to_vec())
}

/// The entries every image XObject states: what it is, how large it is and how deep its samples are.
pub(crate) fn image_base(width: u32, height: u32) -> Vec<(&'static str, Object)> {
    vec![
        ("Type", name("XObject")),
        ("Subtype", name("Image")),
        ("Width", Object::Integer(i64::from(width))),
        ("Height", Object::Integer(i64::from(height))),
        ("BitsPerComponent", Object::Integer(8)),
    ]
}

/// A JPEG carried through as a DCTDecode image XObject, its colour space read from its frame
/// header.
pub(crate) fn jpeg_stream(
    document: &mut Document,
    width: u32,
    height: u32,
    bytes: &[u8],
) -> ObjectId {
    let components = crate::writing::image::jpeg_components(bytes);
    let (color_space, decode) = match components {
        1 => ("DeviceGray", false),
        4 => ("DeviceCMYK", true),
        _ => ("DeviceRGB", false),
    };
    let mut entries = image_base(width, height);
    entries.push(("ColorSpace", name(color_space)));
    if decode {
        entries.push((
            "Decode",
            Object::Array(
                [1, 0, 1, 0, 1, 0, 1, 0]
                    .into_iter()
                    .map(Object::Integer)
                    .collect(),
            ),
        ));
    }
    entries.push(("Filter", name("DCTDecode")));
    document.add_object(Stream::new(Dictionary::from_iter(entries), bytes.to_vec()))
}

/// The subset font embedded as a Type0 CID font, as the object a page's `/Font` entry names.
///
/// `base` is the name the caller draws the font by — the face's own for a produced PDF, the family
/// of whatever face a page drew with — so a page drawn in several faces names each one. The name the
/// dictionary states carries the subset's six-letter tag in front of it, which is what a reader
/// identifies an embedded subset by.
///
/// A `glyf` face's program is an sfnt and goes under `/FontFile2` with a `CIDFontType2` descendant
/// and `/CIDToGIDMap /Identity`; a CFF face's is a bare CFF program and goes under `/FontFile3` with
/// `/Subtype /CIDFontType0C` and a `CIDFontType0` descendant, which maps a CID to a glyph through the
/// program's own charset. Both state the same `/W` array and `/ToUnicode` map, because both carry the
/// glyphs in CID order.
pub(crate) fn embed_font(
    document: &mut Document,
    subset: &Subset,
    face: &Face,
    base: &str,
) -> ObjectId {
    let (file, subtype) = match subset.outlines {
        Outlines::TrueType => ("FontFile2", "CIDFontType2"),
        Outlines::Cff => ("FontFile3", "CIDFontType0"),
    };
    let mut entries =
        Dictionary::from_iter([("Length1", Object::Integer(width_of(subset.program.len())))]);
    if subset.outlines == Outlines::Cff {
        graph::set(&mut entries, "Subtype", name("CIDFontType0C"));
    }
    let program = stream(document, entries, &subset.program);

    // Every metric a PDF's font dictionary states is in the 1000-unit glyph space the dictionary
    // itself declares, whatever the face's own units to the em: a face with 2048 units to the em
    // states its ascent in those units, and a reader would read them as a thousandth of the em.
    let em = face.units_per_em();
    let [x0, y0, x1, y1] = face.font_bbox();
    let stated = subset.name(&crate::font::subset_name(base));
    let descriptor = document.add_object(Object::Dictionary(Dictionary::from_iter([
        ("Type", name("FontDescriptor")),
        ("FontName", name(&stated)),
        ("Flags", Object::Integer(4)),
        ("ItalicAngle", Object::Integer(0)),
        ("StemV", Object::Integer(0)),
        ("Ascent", Object::Integer(metric_space(face.ascender(), em))),
        (
            "Descent",
            Object::Integer(metric_space(face.descender(), em)),
        ),
        (
            "FontBBox",
            Object::Array(
                [x0, y0, x1, y1]
                    .into_iter()
                    .map(|value| Object::Integer(metric_space(value, em)))
                    .collect(),
            ),
        ),
        (
            "CapHeight",
            Object::Integer(metric_space(face.cap_height(), em)),
        ),
        (
            "XHeight",
            Object::Integer(metric_space(face.x_height(), em)),
        ),
        (file, Object::Reference(program)),
    ])));

    let mut entries = vec![
        ("Type", name("Font")),
        ("Subtype", name(subtype)),
        ("BaseFont", name(&stated)),
    ];
    // A `CIDFontType2` states that its CIDs are its glyph ids; a `CIDFontType0` maps a CID to a
    // glyph through the program's own charset, so it states no map of its own.
    if subset.outlines == Outlines::TrueType {
        entries.push(("CIDToGIDMap", name("Identity")));
    }
    entries.extend([
        ("FontDescriptor", Object::Reference(descriptor)),
        ("CIDSystemInfo", Object::Dictionary(cid_system())),
        ("W", widths(subset)),
        ("DW", Object::Integer(i64::from(subset.widths[0]))),
    ]);
    let descendant = document.add_object(Object::Dictionary(Dictionary::from_iter(entries)));

    let unicode = unicode_map(document, subset);
    document.add_object(Object::Dictionary(Dictionary::from_iter([
        ("Type", name("Font")),
        ("Subtype", name("Type0")),
        ("BaseFont", name(&stated)),
        ("Encoding", name("Identity-H")),
        (
            "DescendantFonts",
            Object::Array(vec![Object::Reference(descendant)]),
        ),
        ("ToUnicode", Object::Reference(unicode)),
    ])))
}

/// The widths of every CID the subset carries, in glyph space. CID 0 — the missing glyph, the box
/// the first character no face holds is drawn as — is not in the array: its advance is the
/// dictionary's `/DW`, which is the advance every box takes. A run from CID 1 states the rest in
/// order, the CIDs a later boxed character stands on included.
fn widths(subset: &Subset) -> Object {
    let widths: Vec<Object> = subset
        .widths
        .iter()
        .skip(1)
        .map(|width| Object::Integer(i64::from(*width)))
        .collect();
    if widths.is_empty() {
        Object::Array(Vec::new())
    } else {
        Object::Array(vec![Object::Integer(1), Object::Array(widths)])
    }
}

/// The `/CIDSystemInfo` every embedded subset states: the Identity ordering, in which a CID is the
/// subset's own index.
fn cid_system() -> Dictionary {
    Dictionary::from_iter([
        (
            "Registry",
            Object::String(b"Adobe".to_vec(), lopdf::StringFormat::Literal),
        ),
        (
            "Ordering",
            Object::String(b"Identity".to_vec(), lopdf::StringFormat::Literal),
        ),
        ("Supplement", Object::Integer(0)),
    ])
}

/// The `/ToUnicode` map a subset's font states: the character each CID draws, as a CMap.
fn unicode_map(document: &mut Document, subset: &Subset) -> ObjectId {
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000><ffff>\nendcodespacerange\n",
    );
    let _ = writeln!(cmap, "{} beginbfchar", subset.unicode.len());
    for (code, characters) in &subset.unicode {
        let _ = write!(cmap, "<{code:04X}> <");
        for unit in characters.encode_utf16() {
            let _ = write!(cmap, "{unit:04X}");
        }
        cmap.push_str(">\n");
    }
    cmap.push_str("endbfchar\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
    stream(document, Dictionary::new(), cmap.as_bytes())
}

/// A stream length as the object model states it.
fn width_of(length: usize) -> i64 {
    i64::try_from(length).unwrap_or(i64::MAX)
}

/// A font metric in the 1000-unit glyph space a PDF's font dictionary states metrics in, rounded to
/// the nearest unit the way [`glyph_space`](super::font) rounds an advance.
fn metric_space(value: i16, units_per_em: u16) -> i64 {
    // A face that states no em is refused when it is parsed, and this division is total regardless;
    // such a face is read in the glyph space's own, as [`glyph_space`](super::font) reads it.
    let em = i64::from(if units_per_em == 0 {
        1000
    } else {
        units_per_em
    });
    let scaled = i64::from(value) * 1000;
    // Rounded away from zero, so a descent scales as symmetrically as an ascent.
    if scaled < 0 {
        (scaled - em / 2) / em
    } else {
        (scaled + em / 2) / em
    }
}

/// A page's `/ExtGState`: the fill alpha, and the stroke alpha when one is stated.
pub(crate) fn graphics_state(document: &mut Document, fill: f64, stroke: Option<f64>) -> ObjectId {
    // A dictionary built here states its entries in this order and replaces nothing, so it is written
    // in one expression rather than through `graph::set`.
    let mut entries = vec![
        ("Type".to_string(), name("ExtGState")),
        ("ca".to_string(), real(fill)),
    ];
    if let Some(stroke) = stroke {
        entries.push(("CA".to_string(), real(stroke)));
    }
    document.add_object(Object::Dictionary(Dictionary::from_iter(entries)))
}

/// The resource name a face's own name becomes, in either half: the pages a document is rendered as
/// and the PDF a call produces.
///
/// A face a document embeds is the document's own text, and its PostScript name is the document's to
/// choose: a name holding a space, a `#`, a bracket or a newline would be written raw into the
/// content stream while lopdf escapes it in the resource dictionary, so the two would disagree, and
/// a newline could inject an operator. The key therefore keeps the characters a PDF name states
/// unescaped and replaces every other byte, and a key that is empty or starts with a digit — no name
/// a reader resolves — falls back to `F`. The raw name stays the font dictionary's `/BaseFont`, where
/// lopdf escapes it, and the subset's tag is built from it.
pub(crate) fn resource_key(name: &str) -> String {
    let key: String = name
        .chars()
        .map(|character| match character {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '+' => character,
            _ => '_',
        })
        .collect();
    if key.is_empty() || key.starts_with(|character: char| character.is_ascii_digit()) {
        return "F".to_string();
    }
    key
}

/// Add `id` to the page's own resource dictionary under `category`, returning the name it was given.
///
/// The page's own `/Resources` is used when it states one; an inherited dictionary is copied onto the
/// page first, so the entries the page's existing content resolves keep resolving. The name is
/// [`resource_key`]'s reading of `base`, made unique against the entries already there, so the name
/// written into a content stream is always a name the dictionary states. A `/Resources` or category
/// entry the reference's typed lookup refuses — a value that is neither a dictionary, a null nor a
/// dangling indirect reference — is the engine's own failure, as it is the reference's.
pub(crate) fn add_resource(
    document: &mut Document,
    page: ObjectId,
    category: &str,
    id: ObjectId,
    base: &str,
) -> Result<String, Failure> {
    let mut resources = own_resources(document, page)?;
    let mut entries = match resources.get(category.as_bytes()) {
        Ok(object) => resolved_dictionary(document, object)?.unwrap_or_default(),
        Err(_) => Dictionary::new(),
    };
    let stem = resource_key(base);
    let mut key = stem.clone();
    let mut suffix = 1_usize;
    while entries.has(key.as_bytes()) {
        key = format!("{stem}{suffix}");
        suffix += 1;
    }
    graph::set(&mut entries, key.as_bytes(), Object::Reference(id));
    graph::set(
        &mut resources,
        category.as_bytes(),
        Object::Dictionary(entries),
    );
    match graph::dictionary_mut(document, page) {
        Some(dictionary) => graph::set(dictionary, b"Resources", Object::Dictionary(resources)),
        // The dictionary was copied on the heap and may be nested as deep as the scan builds one, so
        // it is dismantled rather than dropped by the language.
        None => graph::discard(Object::Dictionary(resources)),
    }
    Ok(key)
}

/// The page's own resource dictionary, copied from the nearest ancestor that states one when the page
/// states none.
fn own_resources(document: &Document, page: ObjectId) -> Result<Dictionary, Failure> {
    let mut seen = std::collections::HashSet::new();
    let mut current = page;
    while seen.insert(current) {
        let Some(dictionary) = graph::dictionary(document, current) else {
            break;
        };
        if let Ok(resources) = dictionary.get(b"Resources") {
            return Ok(resolved_dictionary(document, resources)?.unwrap_or_default());
        }
        let Some(parent) = dictionary
            .get(b"Parent")
            .ok()
            .and_then(|parent| parent.as_reference().ok())
        else {
            break;
        };
        current = parent;
    }
    Ok(Dictionary::new())
}

/// A real number as the object model writes it: the format's own reals are single-precision.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the format states a real in single precision"
)]
pub(super) fn real(value: f64) -> Object {
    Object::Real(value as f32)
}

/// The dictionary a file-stated entry is or names, in one step, as the reference's typed lookup reads
/// it: `Ok(None)` for an absent entry, a null or a reference that names nothing, and `Err` for any
/// other value — a reference to a further reference included, which is that lookup throwing.
fn resolved_dictionary(
    document: &Document,
    object: &Object,
) -> Result<Option<Dictionary>, Failure> {
    match graph::deref(&document.objects, object) {
        None | Some(Object::Null) => Ok(None),
        Some(Object::Dictionary(dictionary)) => Ok(Some(graph::clone_dictionary(dictionary))),
        Some(_) => Err(Failure::engine()),
    }
}

/// Append a content stream after the page's own content, wrapping that content in `q`/`Q` first as
/// the reference's own content push does, so an unbalanced state in the page cannot reach the new
/// drawing.
pub(crate) fn push_content(
    document: &mut Document,
    page: ObjectId,
    content: &[u8],
) -> Result<(), Failure> {
    let holder = page::wrap_contents(document, page, b"q\n", b"Q\n")?;
    let stream =
        Object::Reference(document.add_object(Stream::new(Dictionary::new(), content.to_vec())));
    // `wrap_contents` leaves an array: the page's own, or one the page names.
    let values = page::content_array(document, page, holder).ok_or_else(Failure::engine)?;
    values.push(stream);
    Ok(())
}

/// The margin a placement gets by default: the page's own breathing room, kept to a quarter of the
/// visible area on each side where it is too small for both.
pub(super) fn inset(frame: &page::Frame) -> f64 {
    MARGIN.min(frame.width / 4.0).min(frame.height / 4.0)
}

/// One position or angle a page operation states: a finite number no page can carry is refused in
/// the vocabulary's own words.
pub(super) fn point(value: Option<&Value>, name: &str) -> Result<f64, Failure> {
    let max = *vocabulary::pdf_point_abs_max();
    let valid = value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite() && number.abs() <= max);
    valid.ok_or_else(|| {
        Failure::usage(vocabulary().marks.format(
            "pdf_page_point",
            &[
                ("name", name),
                ("max", &js_number(max)),
                ("value", &super::interpolated(value)),
            ],
        ))
    })
}

/// A stated measure of a drawn mark: a value inside `span`, refused with the span's own words. The
/// mark spells the got value under `value`, the name its sentence uses for it.
pub(super) fn measured(
    value: Option<&Value>,
    span: &crate::vocabulary::Span,
    mark: &str,
) -> Result<f64, Failure> {
    value
        .and_then(Value::as_f64)
        .filter(|number| super::in_span(*number, span))
        .ok_or_else(|| {
            Failure::usage(vocabulary().marks.format(
                mark,
                &[
                    ("bounds", &super::span_bounds(span)),
                    ("value", &super::interpolated(value)),
                ],
            ))
        })
}

/// A colour as the reference reads one: exactly `color_digits` hex digits with an optional leading
/// `#`, as three channels in `0..=1`.
pub(super) fn color(value: Option<&Value>) -> Result<(f64, f64, f64), Failure> {
    let digits = *vocabulary::color_digits();
    let text = value.and_then(Value::as_str).unwrap_or_default();
    let digits_text = text.strip_prefix('#').unwrap_or(text);
    let valid = digits_text.len() == usize::try_from(digits).unwrap_or(usize::MAX)
        && digits_text.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !valid {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_color_digits",
            &[
                ("digits", &digits.to_string()),
                ("value", &super::interpolated(value)),
            ],
        )));
    }
    let per = usize::try_from(digits).unwrap_or(0) / 3;
    let channel = |index: usize| -> f64 {
        let start = index * per;
        let end = start + per;
        u8::from_str_radix(&digits_text[start..end], 16).map_or(0.0, |byte| f64::from(byte) / 255.0)
    };
    Ok((channel(0), channel(1), channel(2)))
}

/// The note a mark that reached past the visible area carries.
pub(super) fn past_note(what: &str, pages: &BTreeSet<usize>) -> String {
    let listed: Vec<usize> = pages.iter().copied().collect();
    vocabulary().marks.format(
        "note_pdf_past_area",
        &[
            ("what", what),
            ("named", &crate::reading::page_list(&listed)),
        ],
    )
}

/// A PDF integer as the coordinate the model holds. A coordinate under a billion is exact in a
/// double, and the format's own coordinates are far below that.
#[expect(
    clippy::cast_precision_loss,
    reason = "a PDF coordinate is far inside a double's exact integer range"
)]
fn i64_to_f64(value: i64) -> f64 {
    value as f64
}

/// A rectangle's four corners as the page states them, normalised to a corner pair.
pub(super) fn rectangle(document: &Document, dict: &Dictionary) -> Option<[f64; 4]> {
    let values = dict.get(b"Rect").ok()?;
    let Object::Array(items) = page::resolved(document, values) else {
        return None;
    };
    let numbers: Vec<f64> = items
        .iter()
        .filter_map(|item| match page::resolved(document, item) {
            Object::Integer(value) => Some(i64_to_f64(*value)),
            Object::Real(value) => Some(f64::from(*value)),
            _ => None,
        })
        .collect();
    match numbers.as_slice() {
        [x0, y0, x1, y1] => Some([x0.min(*x1), y0.min(*y1), x0.max(*x1), y0.max(*y1)]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_faces_than_one_report_names_are_counted_in_a_sentence() {
        // A call's text may be written in more faces than a report should print, and the list of them
        // is capped like every other list of names: the rest is a count, in a sentence that states its
        // own plural.
        let max = vocabulary().render.report_names_max;
        let mut files = Vec::new();
        let mut segments = Vec::new();
        for number in 0..=max {
            let family = format!("Fixture Face {number}");
            files.push(
                crate::test_support::font::Builder::new(&family)
                    .glyph(1, 500, &crate::test_support::font::SQUARE_OUTLINE)
                    .map('A', 1)
                    .build(),
            );
            #[expect(
                clippy::cast_precision_loss,
                reason = "a face's position in a test run"
            )]
            let x_pt = number as f64 * 10.0;
            segments.push(set::Segment {
                face: number,
                level: 0,
                x_pt,
                glyphs: vec![set::Placed {
                    id: 1,
                    cluster: 0,
                    unit: 0,
                    x_pt: 0.0,
                    y_pt: 0.0,
                }],
                ascent_pt: 10.0,
                descent_pt: 2.0,
                line_gap_pt: 0.0,
                synthetic_bold: false,
                synthetic_italic: false,
            });
        }
        let faces = set::Faces::of(files);
        let drawn = set::Drawn {
            segments,
            width: 100.0,
            undrawn: BTreeSet::new(),
            events: Vec::new(),
        };
        let mut document = Document::with_version("1.7");
        let text = "A".repeat(max + 1);
        let embedded = embed_runs(&mut document, &faces, [(&drawn, text.as_str())]);
        assert_eq!(
            embedded.notes.len(),
            max + 1,
            "the list is capped and one line states the rest: {:?}",
            embedded.notes
        );
        assert_eq!(
            embedded.notes[max], "1 more face the produced file states",
            "{:?}",
            embedded.notes
        );
    }

    #[test]
    fn the_box_advances_at_the_missing_glyphs_advance() {
        // CID 0 — the missing glyph a character no face draws is boxed as — is not in the `/W`
        // array: the dictionary's `/DW` states its advance, so the box takes the face's
        // missing-glyph advance rather than the format's unstated one em.
        let face = Face::bundled();
        let subset = face
            .subset_glyphs(&[
                (face.mapped('A'), Some("A".to_owned())),
                (0, Some("\u{10FFFD}".to_owned())),
            ])
            .expect("the glyphs fit a subset");
        let mut document = Document::with_version("1.7");
        let id = embed_font(&mut document, &subset, face, "Noto Sans");
        let font = document.get_object(id).expect("the font dictionary");
        let descendant = font
            .as_dict()
            .expect("a dictionary")
            .get(b"DescendantFonts")
            .expect("the descendant fonts")
            .as_array()
            .expect("an array")[0]
            .as_reference()
            .expect("a reference");
        let descendant = document.get_object(descendant).expect("the descendant");
        let entries = descendant.as_dict().expect("a dictionary");
        let default = entries
            .get(b"DW")
            .expect("the default width")
            .as_i64()
            .expect("an integer");
        assert_eq!(
            default,
            i64::from(subset.widths[0]),
            "the box advances at the face's missing-glyph advance"
        );
        let widths = entries
            .get(b"W")
            .expect("the widths")
            .as_array()
            .expect("an array");
        assert_eq!(
            widths[0].as_i64().expect("the first CID"),
            1,
            "the array starts at CID 1: CID 0 is the default width"
        );
    }

    #[test]
    fn a_face_that_states_no_units_to_the_em_still_scales_a_metric() {
        // A face is a document's and its em is its own statement: a division by zero here would be a
        // panic on that document's input, so the em is floored at one unit and a face stating none
        // scales nothing rather than taking the page down.
        assert_eq!(metric_space(1000, 0), 1000);
        assert_eq!(metric_space(-1000, 0), -1000);
        assert_eq!(metric_space(500, 1000), 500);
        assert_eq!(metric_space(-500, 1000), -500);
    }

    #[test]
    fn a_tab_is_four_spaces_and_a_control_character_is_removed() {
        assert_eq!(lines_of("a\tb"), vec!["a    b".to_string()]);
        assert_eq!(lines_of("a\u{8}b\u{b}c"), vec!["abc".to_string()]);
        assert_eq!(
            lines_of("a\r\nb"),
            vec!["a".to_string(), String::new(), "b".to_string()]
        );
    }

    #[test]
    fn a_number_is_the_one_the_reference_writes() {
        assert_eq!(number(2.0), "2");
        assert_eq!(number(2.5), "2.5");
        assert_eq!(number(-0.0), "0");
        assert_eq!(
            number(6.123_233_995_736_766e-17),
            "0.00000000000000006123233995736767"
        );
        assert_eq!(
            number(-6.123_233_995_736_766e-17),
            "-0.00000000000000006123233995736767"
        );
        assert_eq!(number(1e-7), "0.00000009999999999999999");
        assert_eq!(number(1e21), "1000000000000000000000");
        assert_eq!(number(1.234e21), "1234000000000000000000");
    }
}
