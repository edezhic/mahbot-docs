//! Finishing a laid-out document: its bounds, its pictures, and the answer the caller reads.
//!
//! Every family's arm lays out neutral pages and hands them here, so one place checks the page
//! sizes, decides how many pages the picture budget affords, and builds the answer. A document that
//! states no page, or a page past the stated size, is refused with the vocabulary's sentence; a
//! computed page count past the bound is the arm's own truncation to report; a picture the renderer
//! will not draw is that page's own gap, never the document's refusal. The pictures come from a
//! producer the caller supplies: the in-memory rasteriser for the Office arms, the file's own
//! renderer for a PDF, so both are held to the same byte budget.

use crate::font::set::{Event, Style};
use crate::operation::Failure;
use crate::reading::Picture;
use crate::unshown::UnshownKind;
use crate::vocabulary::{Family, vocabulary};

use super::{Item, Laid, Page, Rendered, RenderedPage, lines_of, mark_value, pictures_of};

/// One page's picture, as the producer answered it.
pub(crate) enum PagePicture {
    /// The page was drawn.
    Drawn(Picture),
    /// The page could not be produced at all, which is named rather than passed off as empty.
    Failed,
    /// The pictures already drawn reached the render's byte budget, so this page was not attempted.
    OverBudget,
}

/// The most a page's stated size may be, in points.
fn page_max() -> f64 {
    vocabulary().render.page_pt_max
}

/// The long side every page picture is drawn at, in pixels.
fn long_side() -> u32 {
    vocabulary().reading.raster_long_side_px
}

/// The largest scale a small page may be enlarged by.
fn max_scale() -> f32 {
    vocabulary().reading.raster_max_scale
}

/// The sentence an arm reports a computed page count past the bound with.
pub(crate) fn truncated_mark() -> String {
    vocabulary().marks.format(
        "render_pages_truncated",
        &[("max", &vocabulary().render.pages_max.to_string())],
    )
}

/// Take from `page` the runs it cannot draw, and count the runs that land outside it.
///
/// A run whose stated size is below the tolerance the page places anything to has no ink the picture
/// shows, so it is not part of the page's text: the page names the runs it could not draw, with their
/// words, and the picture and the description then agree. Every word is listed, because a word that is
/// neither drawn nor named is the failure this report exists to prevent; the page's own item bound is
/// what keeps the list finite. A run whose box reaches past the page's edge is drawn where the
/// document puts it and named as a gap, because the picture cannot show the part that falls outside
/// the page — except the runs the arm's own report already named falling outside.
fn gaps(page: &mut Page) {
    let (width, height) = (page.geometry.width_pt, page.geometry.height_pt);
    let mut scaled: Vec<String> = Vec::new();
    let mut beyond = 0_usize;
    page.items.retain(|item| {
        let Item::Text(text) = item else {
            return true;
        };
        if !Page::drawable(text) {
            if !text.text.is_empty() {
                scaled.push(text.text.clone());
            }
            return false;
        }
        if Page::outside(text, width, height) {
            beyond += 1;
        }
        true
    });
    if !scaled.is_empty() {
        page.state(vocabulary().marks.format(
            "render_scaled_away",
            &[
                ("count", &scaled.len().to_string()),
                ("s", crate::support::plural(scaled.len())),
                ("runs", &crate::support::sentence_value(scaled.join(", "))),
            ],
        ));
    }
    // The runs the arm's own line already names as falling outside are counted, not named again.
    let past = beyond.saturating_sub(page.named_outside());
    if past > 0 {
        page.state(vocabulary().marks.format(
            "render_past_edge",
            &[
                ("count", &past.to_string()),
                ("s", crate::support::plural(past)),
            ],
        ));
    }
}

/// State the faces a page's text drew in past the bound a page may draw in: a face past it is not
/// drawn, so its text is a gap the page names rather than a loss nobody mentions.
fn faces_past(page: &mut Page) {
    let past = page.faces_past();
    if past > 0 {
        page.state(vocabulary().marks.format(
            "render_faces_truncated",
            &[
                ("count", &past.to_string()),
                ("max", &vocabulary().render.faces_per_page_max.to_string()),
            ],
        ));
    }
}

/// Finish a family's layout: check its bounds, draw its pages, and answer.
///
/// The producer is given every page and the number of them the picture budget affords: it draws that
/// many pictures and reads every page's text, so a character no glyph covers is named wherever it
/// stands, not only on the pages the budget reached.
pub(crate) fn finish(
    family: Family,
    laid: Laid,
    draw: impl FnOnce(&mut [Page], usize) -> Result<Drawn, Failure>,
) -> Rendered {
    finish_inner(family, laid, draw).0
}

/// [`finish`], also returning the laid-out pages and whether each gave way to the picture budget,
/// for the test-support surface that reads what the neutral page holds beyond its lines and pictures.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn finish_with_pages(
    family: Family,
    laid: Laid,
    draw: impl FnOnce(&mut [Page], usize) -> Result<Drawn, Failure>,
) -> (Rendered, Vec<Page>, Vec<bool>) {
    let (rendered, kept) = finish_inner(family, laid, draw);
    let (pages, over_budget) = kept.unwrap_or_default();
    (rendered, pages, over_budget)
}

/// The laid-out pages and over-budget flags test support keeps beside the answer.
type KeptPages = (Vec<Page>, Vec<bool>);

/// Finish one family's layout, also returning the laid-out pages and over-budget flags for test
/// support to read; the ordinary answer discards them.
fn finish_inner(
    family: Family,
    laid: Laid,
    draw: impl FnOnce(&mut [Page], usize) -> Result<Drawn, Failure>,
) -> (Rendered, Option<KeptPages>) {
    // A document-level loss is one line however many parts of the document state it: two sections
    // that each state two columns are one sentence, not two.
    let mut unshown = laid.unshown;
    let mut seen = std::collections::BTreeSet::new();
    unshown.retain(|line| seen.insert(line.clone()));
    // A note states what the document stated differently from the way it is drawn, so it is not a
    // loss: the document's report and every page's hold losses only, and a note joins neither.
    let notes = laid.notes;
    let mut pages = laid.pages;
    if pages.is_empty() {
        // A document with no page is refused only when the arm found nothing to say about it: a deck
        // whose slides are all hidden, or a workbook whose sheets are, draws no page and names each
        // one, which is an answer rather than a refusal.
        if unshown.is_empty() {
            return (super::refused_mark("render_no_pages"), None);
        }
        return (
            Rendered::Pages {
                family,
                pages: Vec::new(),
                unshown,
                unsupported: Vec::new(),
                notes,
            },
            None,
        );
    }
    for page in &mut pages {
        gaps(page);
        faces_past(page);
    }
    if let Err(rendered) = check_page_sizes(&pages) {
        return (rendered, None);
    }
    let fit = fit_pictures(&mut pages);
    let Drawn {
        mut pictures,
        unsupported,
        notes: drawn_notes,
    } = match draw(&mut pages, fit) {
        Ok(drawn) => drawn,
        Err(failure) => return (Rendered::Refused(failure), None),
    };
    if pictures.len() != fit {
        // A producer that answers fewer pages than it was asked to draw is a defect of this crate,
        // not a document's condition.
        return (Rendered::Refused(Failure::engine()), None);
    }
    pictures.resize_with(pages.len(), || PagePicture::OverBudget);
    // The document's notes are the facts true of the whole document, stated once: what a page found
    // is that page's own notes and is answered with it.
    let defaulted: usize = pages.iter().map(Page::defaulted).sum();
    let (unsupported, more) = unsupported.capped();
    let mut seen_notes = std::collections::BTreeSet::new();
    let notes: Vec<String> = notes
        .into_iter()
        .chain(drawn_notes)
        .chain(face_notes(&pages))
        .chain(page_defaulted(defaulted))
        .chain(more)
        .filter(|line| seen_notes.insert(line.clone()))
        .collect();
    #[cfg(any(test, feature = "test-support"))]
    let over_budget: Vec<bool> = pictures
        .iter()
        .map(|picture| matches!(picture, PagePicture::OverBudget))
        .collect();
    #[cfg(not(any(test, feature = "test-support")))]
    let over_budget = Vec::new();
    let rendered_pages = rendered_pages(&pages, pictures);
    let rendered = Rendered::Pages {
        family,
        pages: rendered_pages,
        unshown,
        unsupported,
        notes,
    };
    (rendered, Some((pages, over_budget)))
}

/// Refuse a page whose stated size is missing or past the bound.
fn check_page_sizes(pages: &[Page]) -> Result<(), Rendered> {
    let max = page_max();
    // Two different faults, two different sentences: a page of no size at all is one the document
    // does not state, and a page past the bound is one it states too large.
    let stated = |value: f64| value.is_finite() && value > 0.0;
    for page in pages {
        if !stated(page.geometry.width_pt) || !stated(page.geometry.height_pt) {
            return Err(Rendered::Refused(Failure::usage(
                vocabulary().marks.format(
                    "render_page_empty",
                    &[
                        ("width", &mark_value(page.geometry.width_pt)),
                        ("height", &mark_value(page.geometry.height_pt)),
                    ],
                ),
            )));
        }
        if page.geometry.width_pt > max || page.geometry.height_pt > max {
            return Err(Rendered::Refused(Failure::usage(
                vocabulary().marks.format(
                    "render_page_size",
                    &[
                        ("width", &mark_value(page.geometry.width_pt)),
                        ("height", &mark_value(page.geometry.height_pt)),
                        ("max", &mark_value(max)),
                    ],
                ),
            )));
        }
    }
    Ok(())
}

/// Fit as many pages as the picture byte budget affords, trimming each page's pictures to the room
/// left, and answer how many pages the producer is asked to draw.
fn fit_pictures(pages: &mut [Page]) -> usize {
    // The pictures are bounded by a byte budget, not by the page count alone: a thousand pages at
    // the stated long side would need gigabytes, and so would the samples of the pictures a page
    // embeds. A page's pictures give way before its own raster does — the largest first, each named
    // as the page's gap — so one large picture cannot cost every page its picture. A part repeated
    // on another page is charged once for the document, not once per placement.
    let budget = vocabulary().render.picture_bytes_max;
    let mut used = 0_u64;
    let mut fit = 0_usize;
    let mut charged: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    for page in pages {
        let raster = picture_bytes(page.geometry.width_pt, page.geometry.height_pt);
        let room = budget.saturating_sub(used);
        // A page is drawn when the budget still holds its own raster; its pictures then give way to
        // what is left. A page the budget cannot hold at all is not drawn, and nothing on it is
        // named as a picture that gave way.
        if raster > room {
            break;
        }
        let charged_bytes = trim_pictures(page, room - raster, &mut charged);
        used = used.saturating_add(raster).saturating_add(charged_bytes);
        fit += 1;
    }
    fit
}

/// Build the answer's pages.
fn rendered_pages(pages: &[Page], pictures: Vec<PagePicture>) -> Vec<RenderedPage> {
    pages
        .iter()
        .zip(pictures)
        .enumerate()
        .map(|(index, (page, picture))| {
            rendered_page(page.identity.number.unwrap_or(index + 1), page, picture)
        })
        .collect()
}

/// The characters no face drew, and how many more there were than the answer names.
///
/// A document may hold more of them than a report should print — a hostile `/ToUnicode` map can name
/// a million — so the list is capped at `report_names_max` and the rest is a count in the document's
/// notes. Both producers collect through [`crate::font::unicode::Undrawn`], which stops listing at the
/// same bound and counts distinct characters from its own bitmap, so no list of a file's own making is
/// ever held whole. `listed` is in the order the characters were met.
pub(crate) struct Unsupported {
    pub(crate) listed: Vec<String>,
    pub(crate) beyond: usize,
}

impl Unsupported {
    /// The characters the answer names, and the line stating how many it does not.
    fn capped(self) -> (Vec<String>, Option<String>) {
        let max = vocabulary().render.report_names_max;
        let (listed, rest) = crate::support::capped(self.listed, max);
        let beyond = self.beyond + rest.len();
        let more = (beyond > 0).then(|| {
            vocabulary().marks.format(
                "render_unsupported_more",
                &[
                    ("count", &beyond.to_string()),
                    ("s", crate::support::plural(beyond)),
                ],
            )
        });
        (listed, more)
    }
}

/// The one note a document whose pages drew a placeholder in a default area states: the page drew
/// what the document stated, so it is not a loss, but where it stood is not what the document said.
fn page_defaulted(count: usize) -> Option<String> {
    (count > 0).then(|| {
        vocabulary().marks.format(
            "render_placeholder_default",
            &[
                ("count", &count.to_string()),
                ("s", crate::support::plural(count)),
            ],
        )
    })
}

/// Whether an event is a fact about the whole document rather than about one page: the family the
/// document names and the face it embeds are the document's own statements, so what the choice made
/// of one of them is stated once for the document however many pages met it. A script, a character,
/// a weight or a face's own layout is what one page's text drew, so those are that page's.
fn document_wide(event: &Event) -> bool {
    matches!(
        event,
        Event::Substituted { .. } | Event::Absent { .. } | Event::Untrusted { .. }
    )
}

/// What the pages say about the faces they were drawn in: one line per event the choice of a face
/// raised that is true of the whole document — the family a named face was drawn in instead, a name
/// the set holds nothing for, and a face that could not be read — in the order the pages met them.
/// Each is printed through its mark, so a reader learns what was done rather than what was asked
/// for. Nothing here is a loss: what a page could not draw is in its own report, and what one page
/// found is in its own notes.
fn face_notes(pages: &[Page]) -> Vec<String> {
    let mut notes = Vec::new();
    for event in pages.iter().flat_map(|page| page.faces.events.iter()) {
        if document_wide(event) {
            notes.push(event_note(event));
        }
    }
    notes
}

/// What one page says about what it drew: the notes its own layout stated, the events that are
/// about this page's own text, and the one line that states a box stands where no face drew the
/// character.
fn page_face_notes(page: &Page) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for line in page
        .report
        .notes
        .iter()
        .cloned()
        .chain(
            page.faces
                .events
                .iter()
                .filter(|event| !document_wide(event))
                .map(event_note),
        )
        .chain(crate::vocabulary::boxes_note(page.report.boxed))
    {
        if seen.insert(line.clone()) {
            notes.push(line);
        }
    }
    let symbols = page.report.symbols_in_order();
    for (face, code) in &symbols {
        notes.push(
            vocabulary()
                .marks
                .format("render_symbol_unknown", &[("face", face), ("code", code)]),
        );
    }
    let beyond = page.report.symbols_beyond();
    if beyond > 0 {
        notes.push(vocabulary().marks.format(
            "render_symbol_more",
            &[
                ("count", &beyond.to_string()),
                ("s", crate::support::plural(beyond)),
            ],
        ));
    }
    notes
}

/// The sentence one event of the face choice prints.
///
/// Every value in it is the document's own text — a family it names, a face's own name, a character,
/// a reason read from a file — so each is flattened before it joins a line: a newline inside a name
/// must not forge a line of the answer.
fn event_note(event: &Event) -> String {
    let marks = &vocabulary().marks;
    let flat = |value: &str| crate::support::sentence_value(value.to_string());
    match event {
        Event::Substituted { named, drawn } => marks.format(
            "render_face_substituted",
            &[("named", &flat(named)), ("drawn", &flat(drawn))],
        ),
        Event::Absent { named } => marks.format("render_face_absent", &[("named", &flat(named))]),
        Event::Script { script, drawn } => marks.format(
            "render_face_script",
            &[("script", &flat(script)), ("drawn", &flat(drawn))],
        ),
        Event::Synthesised { face, style } => {
            let mark = match style {
                Style::Bold => "render_face_synthetic_bold",
                Style::Italic => "render_face_synthetic_italic",
            };
            marks.format(mark, &[("face", &flat(face))])
        }
        Event::Unshaped { face, script } => marks.format(
            "render_face_unshaped",
            &[("face", &flat(face)), ("script", &flat(script))],
        ),
        Event::Untrusted { name, form } => marks.format(
            "render_face_untrusted",
            &[("name", &flat(name)), ("form", &flat(form))],
        ),
        Event::NoOutline { face, character } => marks.format(
            "render_face_no_outline",
            &[
                ("face", &flat(face)),
                ("character", &flat(&character.to_string())),
            ],
        ),
        Event::CutShort { face } => {
            marks.format("render_shape_cut_short", &[("face", &flat(face))])
        }
        Event::Unembedded { face, reason } => marks.format(
            "render_face_unembedded",
            &[("face", &flat(face)), ("reason", &flat(reason))],
        ),
    }
}

/// What a page producer answered: one picture per page it drew, the characters the pages draw that
/// no face the set holds has a glyph for, and the notes its own drawing raised.
pub(crate) struct Drawn {
    /// One answer per page the budget afforded, in order.
    pub(crate) pictures: Vec<PagePicture>,
    /// The characters no glyph covers, once each: in the order the runs met them, and in code-point
    /// order within one run.
    pub(crate) unsupported: Unsupported,
    /// What the producer did that the document's notes must say — for the PDF arm, the faces the file
    /// stated and did not embed and the set supplied. Already one line per fact.
    pub(crate) notes: Vec<String>,
}

/// One page's answer: its picture or the reason it has none, and the description the comparison
/// reads.
fn rendered_page(page_number: usize, page: &Page, picture: PagePicture) -> RenderedPage {
    let mut report = page.report.unshown;
    let (picture, failed) = match picture {
        PagePicture::Drawn(picture) => (Some(picture), false),
        PagePicture::Failed => {
            report.add(UnshownKind::RenderedPage, 1);
            (None, true)
        }
        PagePicture::OverBudget => (None, false),
    };
    let mut unshown = report.drawn();
    unshown.extend(page.report.stated.iter().cloned());
    if page.report.dropped > 0 {
        unshown.push(vocabulary().marks.format(
            "render_items_truncated",
            &[
                ("count", &page.report.dropped.to_string()),
                ("max", &vocabulary().render.items_max_per_page.to_string()),
            ],
        ));
    }
    if picture.is_none() && !failed {
        unshown.push(vocabulary().marks.format(
            "render_picture_not_drawn",
            &[
                ("n", &page_number.to_string()),
                ("max", &vocabulary().render.picture_bytes_max.to_string()),
            ],
        ));
    }
    RenderedPage {
        number: page_number,
        source: page.identity.source.clone(),
        width_pt: page.geometry.width_pt,
        height_pt: page.geometry.height_pt,
        picture,
        lines: lines_of(&page.items),
        pictures: pictures_of(&page.items),
        faces: page.faces.families.clone(),
        notes: page_face_notes(page),
        unshown,
    }
}

/// Take from `page` the picture fills that would not fit `room` bytes: the largest first, so the
/// page keeps as many as it can, suppressing only the picture fill so a shape's outline and other
/// paths remain, and each taken picture is counted as the page's own gap.
fn trim_pictures(
    page: &mut Page,
    room: u64,
    charged: &mut std::collections::BTreeSet<usize>,
) -> u64 {
    let pictures = page_pictures(page);
    let mut needed = 0_u64;
    let mut fresh: Vec<PlacedPicture> = Vec::new();
    for picture in pictures {
        if charged.contains(&picture.pointer) {
            continue;
        }
        needed = needed.saturating_add(picture.bytes);
        fresh.push(picture);
    }
    if needed <= room {
        for picture in &fresh {
            charged.insert(picture.pointer);
        }
        return needed;
    }
    fresh.sort_by(|one, other| other.bytes.cmp(&one.bytes).then(one.at.cmp(&other.at)));
    let mut removed: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    for picture in &fresh {
        if needed <= room {
            break;
        }
        needed = needed.saturating_sub(picture.bytes);
        removed.insert(picture.pointer);
    }
    for item in &mut page.items {
        let Item::Shape(shape) = item else {
            continue;
        };
        let mut suppressed = false;
        for path in &mut shape.paths {
            if matches!(
                &path.fill,
                crate::render::shape::Fill::Picture { picture, .. }
                    if removed.contains(&(std::rc::Rc::as_ptr(picture) as usize))
            ) {
                path.fill = crate::render::shape::Fill::None;
                suppressed = true;
            }
        }
        if suppressed {
            shape.paths.retain(|path| {
                !matches!(path.fill, crate::render::shape::Fill::None) || path.stroke.is_some()
            });
        }
    }
    page.items
        .retain(|item| !crate::render::shape::is_empty(item));
    for picture in &fresh {
        if removed.contains(&picture.pointer) {
            page.add_picture_trimmed(&picture.part);
        } else {
            charged.insert(picture.pointer);
        }
    }
    needed
}

/// One picture part placed on a page, with its item index and decoded bytes.
struct PlacedPicture {
    at: usize,
    pointer: usize,
    part: String,
    bytes: u64,
}

/// Every picture fill on the page, once per part.
fn page_pictures(page: &Page) -> Vec<PlacedPicture> {
    let mut pictures: Vec<PlacedPicture> = Vec::new();
    for (at, item) in page.items.iter().enumerate() {
        let Item::Shape(shape) = item else {
            continue;
        };
        for (picture, paths) in crate::render::shape::pictures(shape) {
            let pointer = std::rc::Rc::as_ptr(picture) as usize;
            let bytes = paths.iter().fold(0_u64, |most, path| {
                let bytes = match &path.fill {
                    crate::render::shape::Fill::Picture { treatment, .. } => {
                        held(picture, treatment)
                    }
                    _ => 0,
                };
                most.max(bytes)
            });
            if let Some(existing) = pictures.iter_mut().find(|seen| seen.pointer == pointer) {
                existing.bytes = existing.bytes.max(bytes);
            } else {
                pictures.push(PlacedPicture {
                    at,
                    pointer,
                    part: picture.part().to_string(),
                    bytes,
                });
            }
        }
    }
    pictures
}

/// The bytes one embedded picture makes the render hold at its peak: the samples it decodes to,
/// held three times for every placement that decodes to a raster; a JPEG carried through as
/// DCTDecode is charged its samples once.
fn held(
    picture: &crate::render::picture::Embedded,
    treatment: &crate::render::shape::PictureTreatment,
) -> u64 {
    let samples = samples(picture);
    if picture.format() == crate::picture::Format::Jpeg && treatment.is_identity() {
        samples
    } else {
        samples.saturating_mul(3)
    }
}

/// The decoded samples one embedded picture allocates, in bytes.
fn samples(picture: &crate::render::picture::Embedded) -> u64 {
    u64::from(picture.width())
        .saturating_mul(u64::from(picture.height()))
        .saturating_mul(4)
}

/// The bytes a page's picture will take, at the stated long side and scale ceiling.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a page's pixel dimensions are far below the integer range"
)]
fn picture_bytes(width_pt: f64, height_pt: f64) -> u64 {
    let long = width_pt.max(height_pt);
    let scale = (f64::from(long_side()) / long).min(f64::from(max_scale()));
    let width = (width_pt * scale).ceil().max(1.0) as u64;
    let height = (height_pt * scale).ceil().max(1.0) as u64;
    width.saturating_mul(height).saturating_mul(4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::page::{
        Fill, FillSpace, Frame, Item, PictureFit, Shape, ShapePath, Transform,
    };
    use crate::render::picture::Embedded;
    use std::rc::Rc;

    #[test]
    fn a_trimmed_picture_is_counted_once_through_the_part_keyed_accounting() {
        let part = "word/media/picture.png";
        let picture = Rc::new(Embedded::new(
            part.to_string(),
            crate::picture::Format::Png,
            Vec::new(),
            image::RgbaImage::new(4, 2),
            1,
        ));
        let path = || ShapePath {
            segments: Vec::new(),
            fill: Fill::Picture {
                picture: Rc::clone(&picture),
                crop: None,
                fit: PictureFit::Stretch,
                alpha: 1.0,
                treatment: Box::default(),
            },
            stroke: None,
            space: FillSpace {
                frame: Frame {
                    width: 10.0,
                    height: 10.0,
                    ..Frame::default()
                },
                transform: Transform::default(),
            },
        };
        let mut page = Page::new(200.0, 200.0);
        page.items.push(Item::Shape(Shape {
            paths: vec![path(), path()],
            effects: Vec::new(),
        }));
        page.add_picture_drawn(part);
        let mut charged = std::collections::BTreeSet::new();
        assert_eq!(trim_pictures(&mut page, 0, &mut charged), 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Picture), 1);
        assert!(page.report.named_pictures.contains(part));
        assert!(!page.report.drawn_pictures.contains(part));
        assert!(page.items.is_empty());
    }
}
