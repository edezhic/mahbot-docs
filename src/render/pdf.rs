//! The PDF arm: the pages the file already holds, drawn by the same renderer the reading uses.
//!
//! A PDF keeps what it has. Its page count and each page's size come from the file's own page tree
//! and page boxes, and a page the file names that the structure reader declined is named by its own
//! number rather than passed off as empty: the pages after it keep their numbers. The file is parsed
//! once: the same parse answers its pages' sizes and draws them. The text and faces a page draws are
//! not described here — the PDF comparison judges the drawing itself, and the reading already reports
//! what the page says — so [`RenderedPage::lines`](super::RenderedPage::lines),
//! [`RenderedPage::pictures`](super::RenderedPage::pictures) and
//! [`RenderedPage::faces`](super::RenderedPage::faces) are empty for this family. What the file
//! states beside its pages — an attached file, a sound or movie annotation — is content no page
//! draws, so the document's report names it in the reading's own kinds rather than leaving it
//! silent.
//!
//! Each page also states what its own drawing did not do as the document asked: a font the
//! interpreter could not use, a picture it could not decode, a content annotation it drew nothing
//! for, and a transparency group it cannot composite as stated. The interpreter's warnings and a
//! bounded scan of the page's annotations and groups supply those lines, each on the page it arose
//! on; the picture stays the interpreter's.
//!
//! # The faces the file does not embed
//!
//! A page that states a face and embeds no program for it is drawn by a face the renderer's set
//! holds: the family or PostScript name the file states, or its metric-compatible counterpart. A
//! carried face of the family's class does not answer the font as a whole — its codes belong to the
//! program the file names — so a font whose codes are not mapped to characters is named absent and
//! the page is drawn in the renderer's own fallback. A composite font is drawn one character at a
//! time: its codes stand for the characters its own `/ToUnicode` map (or the UCS-2 map its character
//! collection names) states, and each character is resolved by the face order a page view applies —
//! which falls to the carried face of the family's class when the family itself is not held, and
//! names the pair substituted. The page is then drawn one pass per face, each pass stating the
//! face's own glyph at the index every code it owns falls back to and nothing at every other index,
//! and the passes make one picture. [`crate::font::set`] makes the resolution and
//! [`crate::font::pdf::draw`] the passes; this arm hands the file's own statement of its fonts
//! through them and prints what they answered.
//!
//! Every face the resolver supplied is named in the document's notes, once per pair however many
//! pages asked: a face the file names that the set does not hold is named absent, and a face drawn in
//! another family is named substituted. When the set holds nothing for a query, the resolver answers
//! hayro's own default, so the page is still drawn.
//!
//! The answer names the face *the file states*, never one the renderer's own classification invented:
//! a standard-font query is the renderer's reading of a simple font, not the file's statement, so the
//! query alone names nothing. Seven shapes are named beside the substitutions, because each is text a
//! reader can see is not what the document meant: a simple font the file names and does not embed and
//! the set holds nothing for, which the format's own standard faces draw because a single-byte font's
//! codes cannot be re-encoded for another face; a program the file states and the renderer could not
//! read; a composite font whose codes name glyphs of one face and nothing else — no `/ToUnicode` map
//! and no character collection the renderer can map them through — and which the face the file names
//! did not draw, so its text cannot be drawn elsewhere; a composite font whose `/ToUnicode` map states
//! no character for the codes its pages draw, so the codes name characters no face was chosen for; a
//! composite font whose dictionary the file compresses out of reach, so its name cannot be
//! redirected; a composite font whose text the page's item bound cut short, which is this reader's
//! limit rather than the file's silence; and a face whose outlines cannot be stated in a program at
//! all, so the text in it is not drawn. Two of the seven are [`crate::font::pdf::Facts`]'s, decided
//! when the file is read: the standard face the set holds nothing for, and the dictionary out of
//! reach. The other five are recorded as the pages are drawn: the program that could not be read and
//! the unmappable font from the queries; the silent map and the font the bound stopped from the
//! survey; and the face whose outlines cannot be stated from the plan.
//!
//! # What the page drew
//!
//! [`RenderedPage::faces`](super::RenderedPage::faces) stays empty — the PDF comparison judges the
//! drawing itself — but the characters the face that drew them could not draw do not: they are
//! named in the document's `unsupported`, the same channel the Office arms use, so a PDF whose text
//! is in a face nothing has is named rather than shown as boxes in silence. The page is interpreted
//! once with a device that draws nothing — the survey that also reads which characters a composite
//! font's codes state, and the index each of them falls back to — and the picture is drawn from the
//! passes the plan makes of it.
//!
//! What is named is a fact about the glyph drawn for the character at the position where it was
//! stated: it is named when that glyph drew nothing — the face's missing glyph, or an empty outline —
//! so an embedded font that drew its characters correctly names nothing, however little else in the
//! file could be drawn, and an embedded font that drew its missing glyph names those characters. A
//! composite font the file does not embed is named by the plan when no face in the set places a
//! character, and the face the plan falls back to draws its missing glyph for it at that position —
//! the box an editor shows, at that glyph's own advance, or the engine's own box where the face
//! states no missing glyph with an outline — with the page noting the boxes it drew:
//! the promise is about the position, not the page, because the same character drawn elsewhere on
//! the page is not the position it was named at. A blank no face maps draws nothing. A code whose
//! map states several characters — a ligature — is drawn when a face's own
//! layout forms them into one glyph, and named character by character when none does; when a face
//! places every character but would draw them as several, the page's losses say that one position
//! holds one glyph. Several codes reaching one index are drawn from the fullest statement the chosen
//! face forms, and where the glyph stands for statements other than the one it was drawn from, the
//! document's notes say so.
//!
//! Invisible text is not read, because it is drawn nowhere by definition — a scanned page's OCR layer
//! is exactly that — and a character the page never shows is not named either.
//!
//! The count is of distinct characters, capped at `report_names_max` with the rest stated as a number,
//! so a file stating a great many characters costs one line rather than a list.
//!
//! **Stated**: hayro decides what it is asking before this resolver is reached, and a non-embedded
//! *simple* font is asked about as a *standard* face rather than under its own name — its name and
//! flags pick the face the renderer would draw it in. Both are recorded when the file is read, so the
//! question is traced back to the font that asked it and the machine's face for the file's own name
//! draws the text. A file stating two simple fonts that ask about the same standard face cannot be
//! told apart that way, and that question is answered the way the renderer would have answered it
//! alone. [`crate::font::pdf::prepare`] rewrites a *composite* font's name so that its query reaches
//! the resolver under the name the file states.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use hayro_current::hayro_interpret::FontResolverFn;
use hayro_current::hayro_syntax::page::Page as PdfPage;
use hayro_current::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use image::RgbaImage;

use super::finish::Unsupported;
use super::pdf_scan;
use crate::font::pdf::warnings::Warnings;
use crate::font::pdf::{self, Answers};
use crate::font::set::{Faces, Placing};
use crate::font::unicode::Undrawn;
use crate::operation::Failure;
use crate::reading::{Picture, RenderError};
use crate::unshown::UnshownKind;
use crate::vocabulary::{Family, vocabulary};

use super::{Laid, Page, Rendered, refused_mark};

/// Render a PDF's pages, answering a face the file states and does not embed from `faces`.
pub(crate) fn render(path: &Path, faces: &Faces) -> Rendered {
    let Ok(bytes) = crate::reading::read_whole(path) else {
        return refused_mark("render_unreadable");
    };
    // The file's own fonts are read first: a composite font's name is rewritten to a token so that
    // hayro's question about it reaches the resolver, and what the file states about each of its
    // fonts is kept for the notes. The bytes are the file's own when nothing needed rewriting.
    let mut prepared = pdf::prepare(bytes);
    // The file's own bytes are handed to the parser, not copied: this arm is the only one that reads
    // a whole file and keeps it. [`pdf::Prepared::read`] is what tries the bytes before a rewrite
    // when the rewrite cannot be read.
    let opened = match prepared.read(|bytes| match open(bytes) {
        Ok(opened) => pdf::Attempt::Read(opened),
        Err(RenderError::PasswordProtected) => pdf::Attempt::Refused,
        Err(_) => pdf::Attempt::Unreadable,
    }) {
        pdf::Attempt::Read(opened) => opened,
        pdf::Attempt::Refused => return refused_mark("render_password_protected"),
        pdf::Attempt::Unreadable => return refused_mark("render_unreadable"),
    };
    // The set and the file's own facts are shared with every page's resolver rather than copied per
    // pass or per page: a page drawn in many passes holds one copy.
    let font_facts = Arc::new(prepared.facts);
    let faces = Arc::new(faces.clone());
    // Every page the file's tree names, in its own order, with the page the structure reader made
    // of it: a page it declined is named where it stood, so the pages after it keep their numbers.
    let declared = opened.declared();
    // The stated count is refused before any page's geometry is read, and it is the count the file
    // states — including the pages this renderer could not produce.
    let bound = vocabulary().render.pages_max;
    if declared.len() > bound {
        return Rendered::Refused(Failure::usage(vocabulary().marks.format(
            "render_pages_max",
            &[
                ("count", &declared.len().to_string()),
                ("max", &bound.to_string()),
            ],
        )));
    }
    if declared.is_empty() {
        return refused_mark("render_no_pages");
    }
    let mut laid = Laid::default();
    // What the file states beside its pages — an attached file, a sound or movie annotation — is
    // content no page draws, so the document's report names it, in the reading's own kinds. The marks
    // walk is contained, so a malformed object costs the report those lines rather than the pages.
    for line in crate::reading::marks::unshown(&opened.pdf).drawn() {
        laid.unshown.push(line);
    }
    let mut delivered: Vec<usize> = Vec::new();
    for (number, page) in &declared {
        match page {
            Some(index) => {
                let (width, height) = opened.size(*index);
                let mut page = Page::new(width, height);
                page.identity.number = Some(*number);
                laid.pages.push(page);
                delivered.push(*index);
            }
            // A page the tree names and the structure reader declined is not one the document does
            // not state: it is named, by its own number, and the pages after it keep theirs.
            None => laid.unshown.push(
                vocabulary()
                    .marks
                    .format("render_page_declined", &[("n", &number.to_string())]),
            ),
        }
    }
    // The faces a page states and does not embed are answered from this set. Hayro may ask the same
    // question on every page, so the answers are collected once per pair and printed by the finishing
    // pass, which is also where the rest of the document's notes are deduplicated.
    let answers = Arc::new(Mutex::new(Answers::default()));
    super::finish::finish(Family::Pdf, laid, |pages, pictures_for| {
        Ok(every_page(
            pages,
            pictures_for,
            &delivered,
            &opened,
            &faces,
            &font_facts,
            &answers,
        ))
    })
}

/// Every page the file delivered, surveyed, named and drawn: one page's survey, plan and picture at a
/// time, in the file's own order.
///
/// Every page is surveyed and named, not only the ones the byte budget gave a picture: a character
/// nothing drew is the document's answer rather than a page's picture. One page's survey and passes are
/// built and dropped before the next page's, so a file of many pages holds one page's plan at a time;
/// the faces it parses are the document's, so a face a page draws with is read and ranked once however
/// many pages ask.
fn every_page(
    pages: &mut [Page],
    pictures_for: usize,
    delivered: &[usize],
    opened: &PdfPages,
    faces: &Arc<Faces>,
    font_facts: &Arc<pdf::Facts>,
    answers: &Arc<Mutex<Answers>>,
) -> super::finish::Drawn {
    let mut unsupported = Undrawn::default();
    let mut placing = Placing::new(faces);
    let mut pictures = Vec::with_capacity(pictures_for);
    for (position, &index) in delivered.iter().enumerate() {
        let within = position < pictures_for;
        // One page's failure is that page's: a panic in its survey, its plan or its picture is the
        // page's own loss, not the document's.
        let drawn = crate::contained::contain_panics(|| {
            let mut warnings = Warnings::default();
            let survey = Arc::new(opened.survey(
                index,
                faces,
                font_facts,
                answers,
                &mut unsupported,
                &mut warnings,
            ));
            if !within {
                // The page's picture budget is spent, so it is named and not drawn: what no face in
                // the set draws is a fact about the document, while the programs a picture would need
                // are not built for a picture this page will not have.
                let (_, losses) =
                    pdf::draw::names(&mut placing, font_facts, &survey, &mut unsupported);
                return PageWork {
                    picture: None,
                    notes: Vec::new(),
                    losses,
                    boxed: 0,
                    warnings,
                    scan: pdf_scan::Findings::default(),
                };
            }
            let planned =
                pdf::draw::plan(faces, &mut placing, font_facts, survey, &mut unsupported);
            let picture = opened.picture(
                index,
                &planned.passes,
                faces,
                font_facts,
                answers,
                &mut warnings,
            );
            let scan = if picture.is_some() {
                crate::contained::contain_panics(|| opened.scan(index)).unwrap_or_default()
            } else {
                pdf_scan::Findings::default()
            };
            PageWork {
                picture,
                notes: planned.notes,
                losses: planned.losses,
                boxed: planned.boxed,
                warnings,
                scan,
            }
        });
        // The page's own lines: a glyph it showed where the document stated several characters is a
        // note, and a statement one position cannot hold or a program this reader could not state is
        // the page's loss. Both belong to the page they were found on and are answered with it.
        let Ok(work) = drawn else {
            if within {
                pictures.push(super::finish::PagePicture::Failed);
            }
            continue;
        };
        let picture = match pages.get_mut(position) {
            Some(page) => record_page(page, work),
            None => work.picture,
        };
        if within {
            pictures.push(match picture {
                Some(picture) => super::finish::PagePicture::Drawn(picture),
                None => super::finish::PagePicture::Failed,
            });
        }
    }
    let notes = answers
        .lock()
        .map_or_default(|answers| answers.lines(font_facts));
    let (listed, beyond) = unsupported.take();
    super::finish::Drawn {
        pictures,
        unsupported: Unsupported { listed, beyond },
        notes,
    }
}

/// What one page's work answered: its picture, the lines its layout raised, and the warnings and
/// scan findings that belong to that page alone.
struct PageWork {
    picture: Option<Picture>,
    notes: Vec<String>,
    losses: BTreeSet<String>,
    boxed: usize,
    warnings: Warnings,
    scan: pdf_scan::Findings,
}

/// Record one page's lines and findings on it, and answer its picture.
fn record_page(page: &mut Page, work: PageWork) -> Option<Picture> {
    for line in work.notes {
        page.note(line);
    }
    for line in work.losses {
        page.state(line);
    }
    let drawn = work.picture.is_some();
    // A box is counted where the picture the page is drawn in lays its ink.
    page.report.boxed = if drawn { work.boxed } else { 0 };
    if drawn && work.warnings.unsupported_font() {
        page.note(
            vocabulary()
                .marks
                .get("render_pdf_font_fallback")
                .to_string(),
        );
    }
    let decoded = if drawn {
        work.warnings.image_decode_failure()
    } else {
        0
    };
    if decoded > 0 {
        page.add_unshown(UnshownKind::Picture, decoded);
    }
    if work.scan.annotations > 0 {
        page.add_unshown(UnshownKind::Annotation, work.scan.annotations);
    }
    if work.scan.group_uncomposited {
        page.note(
            vocabulary()
                .marks
                .get("render_pdf_group_uncomposited")
                .to_string(),
        );
    }
    if let Some(bound) = work.scan.truncated {
        let line = match bound {
            pdf_scan::Bound::Work => vocabulary().marks.format(
                "render_pdf_scan_truncated",
                &[("max", &vocabulary().render.pdf_scan_max.to_string())],
            ),
            pdf_scan::Bound::Depth => vocabulary()
                .marks
                .get("render_pdf_scan_depth_truncated")
                .to_string(),
        };
        page.state(line);
    }
    work.picture
}

/// A PDF opened for rendering: the pages its tree names, their sizes in points, and the same parse
/// that draws them.
///
/// The parse is done once, so a caller that must first decide which pages its picture budget
/// affords does not read the file twice.
pub(super) struct PdfPages {
    pdf: Pdf,
}

impl PdfPages {
    /// Every page the file's tree names, in its own order: its number in the document, counted from
    /// one, and the structure reader's index for the page it made of it — `None` for a page it
    /// declined, which is a page the file states and this renderer cannot produce.
    fn declared(&self) -> Vec<(usize, Option<usize>)> {
        crate::reading::page_tree::entries(&self.pdf)
            .iter()
            .enumerate()
            .map(|(index, entry)| (index + 1, entry.delivered()))
            .collect()
    }

    /// One page's size in points, as the file's own page box states it.
    fn size(&self, index: usize) -> (f64, f64) {
        let page = self.pdf.pages().get(index).expect("a delivered page");
        let (width, height) = page.render_dimensions();
        (f64::from(width), f64::from(height))
    }

    /// What one page's fonts say about the characters they draw, folded into `unsupported`: every
    /// character of any font whose glyph the renderer drew as nothing, and which characters each
    /// composite font the file does not embed states — the plan is what names those no face places.
    ///
    /// The survey is the page's interpretation with a device that draws nothing. It contains nothing
    /// itself: the caller's page loop is the boundary, which is where the plan and the picture it
    /// leads to are contained too.
    fn survey(
        &self,
        index: usize,
        faces: &Arc<Faces>,
        declared: &Arc<crate::font::pdf::Facts>,
        answers: &Arc<Mutex<Answers>>,
        unsupported: &mut Undrawn,
        warnings: &mut Warnings,
    ) -> pdf::draw::Survey {
        let Some(page) = self.pdf.pages().get(index) else {
            return pdf::draw::Survey::default();
        };
        warnings.interpretation(|sink| {
            pdf::draw::survey(page, faces, declared, answers, unsupported, Some(sink))
        })
    }

    fn scan(&self, index: usize) -> pdf_scan::Findings {
        let Some(page) = self.pdf.pages().get(index) else {
            return pdf_scan::Findings::default();
        };
        pdf_scan::page(page)
    }

    /// The pages at `indices` drawn with `fonts`, each as its own answer: the path for a file this
    /// crate wrote, whose every page draws with the faces it embeds, so nothing is surveyed and each
    /// page is drawn once.
    pub(super) fn draw(
        &self,
        indices: &[usize],
        long_side: u32,
        max_scale: f32,
        fonts: &FontResolverFn,
    ) -> Vec<Option<Picture>> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a pixel budget far below the f32 integer range"
        )]
        let long_side = long_side as f32;
        indices
            .iter()
            .map(|index| {
                let page = self.pdf.pages().get(*index).expect("a delivered page");
                crate::contained::contain_panics(|| draw_one(page, long_side, max_scale, fonts))
                    .unwrap_or(Err(RenderError::RenderFailed))
                    .ok()
            })
            .collect()
    }

    /// One page drawn in the passes its survey needs, each as its own answer. One page's failure is
    /// that page's, not the document's: a page that could not be produced is named by the caller
    /// rather than passed off as an empty page.
    fn picture(
        &self,
        index: usize,
        passes: &[Arc<pdf::draw::Pass>],
        faces: &Arc<Faces>,
        declared: &Arc<crate::font::pdf::Facts>,
        answers: &Arc<Mutex<Answers>>,
        warnings: &mut Warnings,
    ) -> Option<Picture> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a pixel budget far below the f32 integer range"
        )]
        let long_side = vocabulary().reading.raster_long_side_px as f32;
        let max_scale = vocabulary().reading.raster_max_scale;
        let page = self.pdf.pages().get(index).expect("a delivered page");
        let image = pdf::draw::picture(
            page, passes, long_side, max_scale, faces, declared, answers, warnings,
        )?;
        Some(picture_of(image))
    }
}

/// One page's pixels, as the picture the answer carries.
fn picture_of(image: RgbaImage) -> Picture {
    let (width, height) = image.dimensions();
    Picture {
        width,
        height,
        rgba: image.into_raw(),
    }
}

/// One page drawn with `fonts`, its pixels as the picture the answer carries.
fn draw_one(
    page: &PdfPage<'_>,
    long_side: f32,
    max_scale: f32,
    fonts: &FontResolverFn,
) -> Result<Picture, RenderError> {
    crate::reading::render_page_image_with(page, long_side, max_scale, fonts, None)
        .map(picture_of)
        .ok_or(RenderError::NoPixels)
}

/// Open a PDF for rendering: the parse a caller asks its page count, its page sizes and its pages
/// from. The bytes are taken rather than copied: the caller built them and has no other use for them.
///
/// # Errors
///
/// The bytes are not a readable PDF, need a password, or the parser panicked on them.
pub(super) fn open(bytes: Vec<u8>) -> Result<PdfPages, RenderError> {
    crate::contained::contain_panics(|| {
        let pdf = match Pdf::new(bytes) {
            Ok(pdf) => pdf,
            Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
                return Err(RenderError::PasswordProtected);
            }
            Err(_) => return Err(RenderError::NotPdf),
        };
        Ok(PdfPages { pdf })
    })
    .unwrap_or(Err(RenderError::NotPdf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation::{Destination, Request, execute};
    use crate::test_support::font::Builder;
    use serde_json::{Map, json};

    use crate::test_support::font::SQUARE_OUTLINE;

    /// A one-page PDF with nothing drawn on it, so a mark's own ink is the only ink.
    fn blank_pdf() -> Vec<u8> {
        use lopdf::{Dictionary, Document, Object};

        let mut document = Document::with_version("1.7");
        let pages = document.new_object_id();
        let page = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Page".to_vec())),
            ("Parent", Object::Reference(pages)),
            (
                "MediaBox",
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Integer(300),
                    Object::Integer(300),
                ]),
            ),
        ])));
        document.objects.insert(
            pages,
            Object::Dictionary(Dictionary::from_iter([
                ("Type", Object::Name(b"Pages".to_vec())),
                ("Kids", Object::Array(vec![Object::Reference(page)])),
                ("Count", Object::Integer(1)),
            ])),
        );
        let catalog = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Catalog".to_vec())),
            ("Pages", Object::Reference(pages)),
        ])));
        document.trailer.set("Root", Object::Reference(catalog));
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("a written PDF");
        bytes
    }

    /// The `pdf_text` mark "A" drawn into the first page of a blank fixture, as the writer produced
    /// it. One character is enough: its glyph is the first the subset carries, so its CID is one and
    /// a face supplied for the font draws it at the glyph's own id.
    fn drawn_pdf(directory: &Path) -> Vec<u8> {
        let input = directory.join("input.pdf");
        std::fs::write(&input, blank_pdf()).expect("the fixture is written");
        let mut values = Map::new();
        values.insert("input".to_owned(), json!(input.to_string_lossy()));
        values.insert("text".to_owned(), json!("A"));
        let outcome = execute(&Request {
            operation: "pdf_text".to_owned(),
            values,
            destination: Destination {
                directory: directory.to_path_buf(),
                base_name: "drawn".to_owned(),
            },
        });
        assert_eq!(
            outcome.failure, None,
            "the mark is drawn: {:?}",
            outcome.failure
        );
        std::fs::read(&outcome.outputs[0]).expect("the produced file")
    }

    /// The same file with every font program removed from its descriptors: a file that states its
    /// faces and embeds none of them, under the family `named`.
    ///
    /// The subset's name is changed to `named` because hayro classifies any font name that contains
    /// "sans" as a standard Helvetica, which would hide the file's own name from the resolver; a name
    /// that states no standard face keeps the query a fallback, which is what a face the file states
    /// and does not embed produces.
    fn without_font_programs(bytes: &[u8], named: &str) -> Vec<u8> {
        let mut document = lopdf::Document::load_mem(bytes).expect("a readable PDF");
        let ids: Vec<lopdf::ObjectId> = document.objects.keys().copied().collect();
        for id in ids {
            if let Ok(lopdf::Object::Dictionary(entries)) = document.get_object_mut(id) {
                entries.remove(b"FontFile");
                entries.remove(b"FontFile2");
                entries.remove(b"FontFile3");
                for key in [b"BaseFont".as_slice(), b"FontName".as_slice()] {
                    if entries
                        .get(key)
                        .is_ok_and(|value| value.as_name().is_ok_and(|name| name.contains(&b'+')))
                    {
                        entries.set(key, lopdf::Object::Name(named.as_bytes().to_vec()));
                    }
                }
            }
        }
        let mut out = Vec::new();
        document.save_to(&mut out).expect("a written PDF");
        out
    }

    /// A one-page PDF whose only font is a CID font that names `collection` and embeds no program,
    /// drawing the two-byte code `cid`.
    fn cid_pdf(cid: u16, collection: &str) -> Vec<u8> {
        use lopdf::{Dictionary, Document, Object, Stream, StringFormat};

        let mut document = Document::with_version("1.7");
        let pages = document.new_object_id();
        let descriptor = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"FontDescriptor".to_vec())),
            ("FontName", Object::Name(b"Widget-CJK".to_vec())),
            ("Flags", Object::Integer(4)),
            (
                "FontBBox",
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(-200),
                    Object::Integer(1000),
                    Object::Integer(800),
                ]),
            ),
            ("ItalicAngle", Object::Integer(0)),
            ("Ascent", Object::Integer(800)),
            ("Descent", Object::Integer(-200)),
            ("CapHeight", Object::Integer(700)),
            ("StemV", Object::Integer(80)),
        ])));
        let descendant = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Font".to_vec())),
            ("Subtype", Object::Name(b"CIDFontType2".to_vec())),
            ("BaseFont", Object::Name(b"Widget-CJK".to_vec())),
            (
                "CIDSystemInfo",
                Object::Dictionary(Dictionary::from_iter([
                    (
                        "Registry",
                        Object::String(b"Adobe".to_vec(), StringFormat::Literal),
                    ),
                    (
                        "Ordering",
                        Object::String(collection.as_bytes().to_vec(), StringFormat::Literal),
                    ),
                    ("Supplement", Object::Integer(4)),
                ])),
            ),
            ("FontDescriptor", Object::Reference(descriptor)),
            ("CIDToGIDMap", Object::Name(b"Identity".to_vec())),
            ("DW", Object::Integer(1000)),
        ])));
        let font = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Font".to_vec())),
            ("Subtype", Object::Name(b"Type0".to_vec())),
            ("BaseFont", Object::Name(b"Widget-CJK".to_vec())),
            ("Encoding", Object::Name(b"Identity-H".to_vec())),
            (
                "DescendantFonts",
                Object::Array(vec![Object::Reference(descendant)]),
            ),
        ])));
        let content = format!("BT /F1 48 Tf 50 150 Td <{cid:04X}> Tj ET");
        let contents = document.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
        let page = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Page".to_vec())),
            ("Parent", Object::Reference(pages)),
            (
                "MediaBox",
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Integer(300),
                    Object::Integer(300),
                ]),
            ),
            (
                "Resources",
                Object::Dictionary(Dictionary::from_iter([(
                    "Font",
                    Object::Dictionary(Dictionary::from_iter([("F1", Object::Reference(font))])),
                )])),
            ),
            ("Contents", Object::Reference(contents)),
        ])));
        document.objects.insert(
            pages,
            Object::Dictionary(Dictionary::from_iter([
                ("Type", Object::Name(b"Pages".to_vec())),
                ("Kids", Object::Array(vec![Object::Reference(page)])),
                ("Count", Object::Integer(1)),
            ])),
        );
        let catalog = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Catalog".to_vec())),
            ("Pages", Object::Reference(pages)),
        ])));
        document.trailer.set("Root", Object::Reference(catalog));
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("a written PDF");
        bytes
    }

    /// The document's notes, requiring its pages.
    fn notes_of(path: &Path, faces: &Faces) -> Vec<String> {
        match render(path, faces) {
            Rendered::Pages { notes, .. } => notes,
            Rendered::Refused(failure) => {
                panic!("refused {}: {}", failure.class, failure.reason);
            }
        }
    }

    /// Whether a page's picture has any pixel darker than mid-grey.
    fn has_ink(path: &Path, faces: &Faces) -> bool {
        match render(path, faces) {
            Rendered::Pages { pages, .. } => pages
                .first()
                .and_then(|page| page.picture.as_ref())
                .is_some_and(|picture| picture.rgba.chunks(4).any(|pixel| pixel[0] < 128)),
            Rendered::Refused(failure) => {
                panic!("refused {}: {}", failure.class, failure.reason);
            }
        }
    }

    #[test]
    fn a_pdf_that_names_a_face_and_embeds_none_is_drawn_in_the_face_the_set_supplies() {
        let directory = tempfile::TempDir::new().expect("a directory");
        let bytes = without_font_programs(&drawn_pdf(directory.path()), "Calibri");
        let path = directory.path().join("named.pdf");
        std::fs::write(&path, &bytes).expect("the file is written");

        // The set holds the family a suite draws Calibri with, and not Calibri itself: the file's face
        // is drawn in that family, which keeps the family's own advances and shape, so the page says
        // nothing. The face is built here rather than installed, so the silence is what this test
        // states; the absent half below is the one that also checks the page is drawn.
        let counterpart = Faces::of(vec![
            Builder::new("Carlito")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('A', 1)
                .build(),
        ]);
        let notes = notes_of(&path, &counterpart);
        assert!(
            !notes.iter().any(|line| line.contains("Calibri")),
            "a counterpart is not a substitution: {notes:?}"
        );
    }

    #[test]
    fn a_face_the_file_names_and_the_set_holds_nothing_for_is_named_with_what_drew_it() {
        let directory = tempfile::TempDir::new().expect("a directory");
        let bytes = without_font_programs(&drawn_pdf(directory.path()), "Widget-Regular");
        let path = directory.path().join("named.pdf");
        std::fs::write(&path, &bytes).expect("the file is written");

        // The set holds no family the file names, but the file's own map says which characters its
        // codes stand for: the carried face of the family's class draws them, and the answer names
        // the pair rather than leaving a reader to guess which face they are looking at.
        let held = Faces::carried();
        assert!(has_ink(&path, held), "the page draws its text");
        let notes = notes_of(&path, held);
        assert!(
            notes.iter().any(|line| line.contains("Widget")
                && line.contains("Liberation Sans")
                && line.contains("instead")),
            "the face that drew it is named with the name the file states: {notes:?}"
        );
        assert!(
            !notes
                .iter()
                .any(|line| line.contains("Widget") && line.contains("do not have")),
            "the file's text is drawn, so its face is not named absent: {notes:?}"
        );
    }

    #[test]
    fn a_pdf_that_names_a_cjk_face_and_embeds_none_is_drawn_or_named_absent_as_the_machine_allows()
    {
        let system = Faces::system();
        // The face the order reaches for Han, and the glyph it draws the witness with. The page is
        // built to draw exactly that glyph, so the ink is the face's own.
        let han = Placing::new(system)
            .place('国', &[], false, false)
            .0
            .filter(|reached| reached.glyph != 0)
            .map(|reached| reached.glyph);
        let (cid, held) = han.map_or((1, false), |glyph| (glyph, true));
        let directory = tempfile::TempDir::new().expect("a directory");
        let path = directory.path().join("cjk.pdf");
        std::fs::write(&path, cid_pdf(cid, "GB1")).expect("the file is written");

        let notes = notes_of(&path, system);
        if held {
            assert!(
                has_ink(&path, system),
                "the machine holds a Han face, so the page draws its text"
            );
            assert!(
                notes
                    .iter()
                    .any(|line| line.contains("Widget") && line.contains("instead")),
                "the machine holds a Han face, so the substitution is named: {notes:?}"
            );
        } else {
            assert!(
                notes
                    .iter()
                    .any(|line| line.contains("Widget") && line.contains("do not have")),
                "the machine holds no Han face, so the face is named absent: {notes:?}"
            );
        }
    }

    #[test]
    fn a_composite_face_whose_name_resembles_a_standard_family_is_resolved_by_its_own_name() {
        let directory = tempfile::TempDir::new().expect("a directory");
        let embedded = drawn_pdf(directory.path());
        // The name contains "sans", which hayro reads as Helvetica: without the file's own font
        // dictionaries being read first, this page would draw Helvetica's boxes and say nothing.
        // The family is one the crate carries, so the face the file names is a real program.
        let bytes = without_font_programs(&embedded, "DejaVu Sans");
        let path = directory.path().join("named.pdf");
        std::fs::write(&path, &bytes).expect("the file is written");

        assert!(
            has_ink(&path, Faces::carried()),
            "the face the file names draws its text, not the standard face its name resembles"
        );
        // A set that holds nothing of the kind names the file's face rather than passing it over.
        let notes = notes_of(&path, &Faces::of(Vec::new()));
        assert!(
            notes
                .iter()
                .any(|line| line.contains("DejaVu Sans") && line.contains("do not have")),
            "the face the file names is named absent: {notes:?}"
        );
    }

    #[test]
    fn a_program_the_file_states_and_the_renderer_cannot_read_is_named() {
        let directory = tempfile::TempDir::new().expect("a directory");
        // The file states a program for a composite font and the program is not one: the renderer
        // reads no glyphs from it, and the answer says the program could not be read rather than
        // drawing the standard face's boxes in silence.
        let mut document =
            lopdf::Document::load_mem(&drawn_pdf(directory.path())).expect("a readable PDF");
        let ids: Vec<lopdf::ObjectId> = document.objects.keys().copied().collect();
        let mut damaged = Vec::new();
        for id in &ids {
            let Ok(lopdf::Object::Dictionary(entries)) = document.get_object(*id) else {
                continue;
            };
            for key in [
                b"FontFile".as_slice(),
                b"FontFile2".as_slice(),
                b"FontFile3".as_slice(),
            ] {
                if let Ok(reference) = entries.get(key).and_then(lopdf::Object::as_reference) {
                    damaged.push(reference);
                }
            }
        }
        assert!(!damaged.is_empty(), "the fixture embeds a program");
        for id in damaged {
            if let Ok(lopdf::Object::Stream(stream)) = document.get_object_mut(id) {
                stream.content = b"not a font program".to_vec();
            }
        }
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("a written PDF");
        let path = directory.path().join("damaged.pdf");
        std::fs::write(&path, &bytes).expect("the file is written");

        let notes = notes_of(&path, &Faces::of(Vec::new()));
        assert!(
            notes
                .iter()
                .any(|line| line.contains("could not be read") && line.contains("NotoSans")),
            "the damaged program is named: {notes:?}"
        );
    }
}
