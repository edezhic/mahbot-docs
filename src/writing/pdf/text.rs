//! `pdf_text`: draw one line (or several) into the pages a request names, optionally inside a
//! stamped box, in the faces the writer draws with. Existing text is never reflowed; a mark that
//! reaches past the visible area is drawn anyway and named in a note.
//!
//! A line is drawn as the shaper placed it: every face the line's characters were chosen in carries
//! one subset of exactly the glyphs the line names, and the line is written as one positioned run per
//! stretch of glyphs that continue each other. The engine's own face draws every character it can
//! ([`set::Faces::writer`]'s doc states why a Latin call's bytes are unchanged), and a character it
//! cannot draw is drawn from a face the machine installs — a Chinese mark is Chinese, not a blank box.
//! A character no available face can draw is named in the answer's `unsupported` list and drawn as
//! the box the face's missing glyph gives it, at that glyph's advance.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::draw;
use super::font::Face;
use super::page;
use super::{Produced, editable, page_indices};
use crate::font::set;
use crate::operation::{Failure, Request};
use crate::vocabulary;
use crate::writing::js_truthy;

/// The leading a multi-line run states: pdf-lib's `PDFPage.lineHeight`, fixed whatever the size.
const LINE_HEIGHT: f64 = 24.0;

/// Draw the request's text into the pages it names.
#[expect(
    clippy::too_many_lines,
    reason = "the operation reads the request, draws on each page and gathers the marks it cut in one pass"
)]
pub(super) fn run(request: &Request, produced: &mut Produced) -> Result<(), Failure> {
    let page::Opened {
        mut document,
        pages: ids,
        ancestry,
        ..
    } = editable(request, produced)?;
    // The marks are validated before a page is touched, in this order, so a request with two faults
    // is refused for the first.
    let size = match request.values.get("size") {
        None => 12.0,
        value => draw::measured(value, vocabulary::dimension_points(), "pdf_text_size")?,
    };
    let (red, green, blue) = match request.values.get("color") {
        None => (0.0, 0.0, 0.0),
        value => draw::color(value)?,
    };
    let rotate = match request.values.get("rotate") {
        None => 0.0,
        value => draw::point(value, "rotate")?,
    };
    let opacity = match request.values.get("opacity") {
        None => None,
        Some(value) => Some(draw::measured(
            Some(value),
            vocabulary::pdf_opacity(),
            "pdf_text_opacity",
        )?),
    };
    let text = request
        .values
        .get("text")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let stamp = request.values.get("stamp").is_some_and(js_truthy);

    let indices = page_indices(&ids, request.values.get("pages"))?;
    let any_page = !indices.is_empty();
    let face = Face::bundled();
    let lines = draw::lines_of(&text);
    let faces = set::Faces::writer();
    let drawn: Vec<set::Drawn> = lines
        .iter()
        .map(|line| draw::shape(faces, line, size))
        .collect();
    let draw::EmbeddedFonts { fonts, notes } = draw::embed_runs(
        &mut document,
        faces,
        drawn
            .iter()
            .zip(&lines)
            .map(|(drawn, line)| (drawn, line.as_str())),
    );
    produced.notes.extend(notes);
    // The graphics state each action states: text sets a fill alpha, the stamp's border both. A
    // state is built only where it is named, so a solid mark or a call that reaches no page leaves
    // no unreferenced graphics state behind.
    let text_alpha = opacity
        .filter(|_| any_page)
        .map(|alpha| draw::graphics_state(&mut document, alpha, None));
    let stamp_alpha = opacity
        .filter(|_| any_page && stamp)
        .map(|alpha| draw::graphics_state(&mut document, alpha, Some(alpha)));

    // The marks a page could not show whole: the text's own line, or the stamp's box around it. The
    // width is the widest line's, in the faces the lines are drawn in: a Chinese mark is as wide as
    // the face that draws it, not as the missing glyph the engine's own face would give it.
    let mut past = BTreeSet::new();
    let mut stamp_cut = false;
    let width = drawn.iter().map(|drawn| drawn.width).fold(0.0, f64::max);
    let height = face.height(size);
    for index in indices {
        let id = ids[index];
        let frame = page::frame(&document, &ancestry, id)?;
        let x = match request.values.get("x") {
            None => draw::inset(&frame),
            value => draw::point(value, "x")?,
        };
        let y = match request.values.get("y") {
            None => frame.height / 2.0,
            value => draw::point(value, "y")?,
        };
        let anchor = frame.to_user(x, frame.height - y);
        // What the call draws, in user space: the text's own line from its anchor, and the stamp's
        // border around it. The caller's rotation is about the anchor, as both are drawn.
        let mut marks = vec![(anchor, width, height, false)];
        if stamp {
            marks.push((
                (anchor.0 - 8.0, anchor.1 - 8.0),
                width + 16.0,
                size + 16.0,
                true,
            ));
        }
        let radians = rotate.to_radians();
        let (cos, sin) = (radians.cos(), radians.sin());
        for ((mark_x, mark_y), mark_width, mark_height, is_stamp) in marks {
            let corners = [
                (0.0, 0.0),
                (mark_width, 0.0),
                (0.0, mark_height),
                (mark_width, mark_height),
            ]
            .map(|(dx, dy)| {
                frame.to_display(mark_x + dx * cos - dy * sin, mark_y + dx * sin + dy * cos)
            });
            let x0 = corners
                .iter()
                .map(|corner| corner.0)
                .fold(f64::INFINITY, f64::min);
            let y0 = corners
                .iter()
                .map(|corner| corner.1)
                .fold(f64::INFINITY, f64::min);
            let x1 = corners
                .iter()
                .map(|corner| corner.0)
                .fold(f64::NEG_INFINITY, f64::max);
            let y1 = corners
                .iter()
                .map(|corner| corner.1)
                .fold(f64::NEG_INFINITY, f64::max);
            if x0 >= 0.0 && y0 >= 0.0 && x1 <= frame.width && y1 <= frame.height {
                continue;
            }
            if is_stamp {
                stamp_cut = true;
            }
            past.insert(index + 1);
        }

        // Every face the call draws in is named on this page, once: the run below states the one it
        // is drawn with, and the reference's own header states the first of them.
        let mut keys: BTreeMap<usize, String> = BTreeMap::new();
        for (index, embedded) in &fonts {
            keys.insert(
                *index,
                draw::add_resource(&mut document, id, "Font", embedded.id, &embedded.base)?,
            );
        }
        let text_state = text_alpha
            .map(|state| draw::add_resource(&mut document, id, "ExtGState", state, "GS"))
            .transpose()?;
        let stamp_state = stamp_alpha
            .map(|state| draw::add_resource(&mut document, id, "ExtGState", state, "GS"))
            .transpose()?;
        let state_of =
            |key: &Option<String>| key.as_ref().map_or_default(|key| format!("/{key} gs "));
        let mut content = String::new();
        if stamp {
            let box_width = width + 16.0;
            let box_height = size + 16.0;
            let _ = writeln!(
                content,
                "q {}0.7 0 0 RG 1.5 w 1 0 0 1 {} {} cm {} cm 0 0 m 0 {} l {} {} l {} 0 l h S Q",
                state_of(&stamp_state),
                draw::number(anchor.0 - 8.0),
                draw::number(anchor.1 - 8.0),
                matrix((0.0, 0.0), rotate),
                draw::number(box_height),
                draw::number(box_width),
                draw::number(box_height),
                draw::number(box_width),
            );
        }
        // The header states the fill and the alpha only: every run states its own font and size in
        // the `Tf` [`draw::placed`] writes, and no operator here consumes a leading, so neither a
        // `Tf` nor a `TL` belongs at the top of the block.
        let _ = write!(
            content,
            "q {}BT {} {} {} rg",
            state_of(&text_state),
            draw::number(red),
            draw::number(green),
            draw::number(blue),
        );
        for (number, drawn) in drawn.iter().enumerate() {
            let origin = draw::turned(anchor, rotate, 0.0, -LINE_HEIGHT * ordinal(number));
            draw::line(
                &mut content,
                &fonts,
                &keys,
                faces,
                &lines[number],
                drawn,
                origin,
                size,
                rotate,
            );
        }
        content.push_str(" ET Q\n");
        draw::push_content(&mut document, id, content.as_bytes())?;
    }
    produced.push(&page::save(document, !ids.is_empty())?)?;
    if any_page {
        for drawn in &drawn {
            produced.unsupported.note(drawn);
        }
    }
    if !past.is_empty() {
        produced.notes.push(draw::past_note(
            if stamp_cut { "stamp" } else { "text" },
            &past,
        ));
    }
    Ok(())
}

/// The `a b c d e f` a rotated mark states about `origin`.
fn matrix(origin: (f64, f64), rotate: f64) -> String {
    let radians = rotate.to_radians();
    let (cos, sin) = (radians.cos(), radians.sin());
    format!(
        "{} {} {} {} {} {}",
        draw::number(cos),
        draw::number(sin),
        draw::number(-sin),
        draw::number(cos),
        draw::number(origin.0),
        draw::number(origin.1),
    )
}

/// A line's own number, as the multiple of the leading its baseline stands below the mark's anchor.
#[expect(
    clippy::cast_precision_loss,
    reason = "a line count is far below the integers a double states exactly"
)]
fn ordinal(number: usize) -> f64 {
    number as f64
}
