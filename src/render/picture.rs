//! Decoding and embedding a page's pictures: each part is decoded once and the decoded raster is
//! shared by every placement of it; the treatment a placement states is applied to its own copy.

use std::rc::Rc;

use image::RgbaImage;
use lopdf::{Dictionary, Object};

use crate::picture::Format;
use crate::vocabulary::vocabulary;
use crate::writing::pdf::draw;
use crate::writing::pdf::graph::Document;

use super::package::Package;
use super::page::{Frame, Page, PictureTreatment, Transform};

/// One picture part the render decoded once: its part, bytes, primary raster and image count.
#[derive(Debug)]
pub(crate) struct Embedded {
    part: String,
    format: Format,
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    images: usize,
    decoded: RgbaImage,
}

impl Embedded {
    pub(crate) fn new(
        part: String,
        format: Format,
        bytes: Vec<u8>,
        decoded: RgbaImage,
        images: usize,
    ) -> Self {
        let (width, height) = (decoded.width(), decoded.height());
        Self {
            part,
            format,
            bytes,
            width,
            height,
            images,
            decoded,
        }
    }

    pub(crate) fn part(&self) -> &str {
        &self.part
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn images(&self) -> usize {
        self.images
    }

    pub(crate) fn format(&self) -> Format {
        self.format
    }

    pub(crate) fn decoded(&self) -> &RgbaImage {
        &self.decoded
    }
}

/// The image XObjects this render has embedded, keyed by the picture part and its treatment so a
/// repeated part embeds once.
#[derive(Default)]
pub(crate) struct Cache {
    objects: Vec<(Rc<Embedded>, PictureTreatment, lopdf::ObjectId)>,
}

impl Cache {
    /// One picture as an image XObject, from the raster resolved for it.
    pub(crate) fn embed(
        &mut self,
        document: &mut Document,
        picture: &Rc<Embedded>,
        treatment: &PictureTreatment,
    ) -> lopdf::ObjectId {
        if let Some((_, _, id)) = self.objects.iter().find(|(held, held_treatment, _)| {
            Rc::ptr_eq(held, picture) && held_treatment == treatment
        }) {
            return *id;
        }
        let id = if picture.format() == Format::Jpeg && treatment.is_identity() {
            draw::jpeg_stream(document, picture.width(), picture.height(), picture.bytes())
        } else {
            raster_stream(document, picture.decoded(), treatment)
        };
        self.objects
            .push((Rc::clone(picture), treatment.clone(), id));
        id
    }
}

/// What a picture's page states about a drawn picture: that it was drawn through its raster
/// preview, that its part carries more than one image, and its alt text. Each is a statement, not a
/// loss; a picture drawn through a path that succeeded is never also counted as not drawn.
fn note_drawn(
    page: &mut Page,
    package: &Package<'_>,
    part: &str,
    images: usize,
    alt: Option<&str>,
    svg_part: Option<&str>,
) {
    let svg_preview = svg_part.filter(|svg| package.is_drawing_part(svg));
    if let Some(svg) = svg_preview {
        package.mark_previewed(svg);
    } else if let Some(svg) = svg_part {
        package.mark_placed(svg);
    }
    let name = picture_name(part, svg_part);
    page.add_picture_drawn(part);
    let marks = &vocabulary().marks;
    if svg_preview.is_some() || package.previewed(part) {
        page.note(marks.format("render_picture_preview", &[("name", &name)]));
    }
    if images > 1 {
        page.note(marks.format(
            "render_picture_frames",
            &[("name", &name), ("count", &images.to_string())],
        ));
    }
    note_alt(page, &name, alt);
}

/// Count a picture the page could not draw and state its alt text; the SVG preview part, if any,
/// is placed so the document census does not count it again.
fn note_undrawn(
    page: &mut Page,
    package: &Package<'_>,
    part: &str,
    alt: Option<&str>,
    svg_part: Option<&str>,
) {
    let named = page.add_picture_unshown(part);
    if let Some(svg) = svg_part {
        package.mark_placed(svg);
    }
    if named {
        let name = picture_name(part, svg_part);
        note_alt(page, &name, alt);
    }
}

pub(crate) fn picture_name(part: &str, svg_part: Option<&str>) -> String {
    let named = svg_part.unwrap_or(part);
    let name = named.rsplit('/').next().unwrap_or(named);
    crate::support::sentence_value(name.to_string())
}

fn note_alt(page: &mut Page, name: &str, alt: Option<&str>) {
    if let Some(alt) = alt.map(str::trim).filter(|text| !text.is_empty()) {
        let alt = crate::support::sentence_value(alt.to_string());
        page.note(vocabulary().marks.format(
            "render_picture_alt",
            &[("name", name), ("alt", alt.as_str())],
        ));
    }
}

/// Place a picture fill as a shape on `page`: resolve its part, set the fill, count its issues and
/// note what it states. Answers the item `build` makes beside the text geometry it derived, or
/// `None` when the shape draws no paths.
pub(crate) fn place(
    page: &mut Page,
    package: &Package<'_>,
    fill: &crate::render::shape::paint::PictureFill,
    alt: Option<&str>,
    mut paint: crate::render::shape::ShapePaint,
    issues: Vec<crate::render::shape::Issue>,
    build: impl FnOnce(
        crate::render::shape::ShapePaint,
    ) -> (super::page::Item, Option<Frame>, Option<Transform>),
) -> (Option<super::page::Item>, Option<Frame>, Option<Transform>) {
    let resolved = [fill.part.as_deref(), fill.svg_part.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|part| package.picture(part).map(|picture| (part, picture)));
    if let Some((_, picture)) = &resolved {
        paint.fill = fill.fill_with(Rc::clone(picture));
        crate::render::shape::note_picture_issues(page, issues);
    } else if let Some(part) = fill.part.as_deref().or(fill.svg_part.as_deref()) {
        note_undrawn(page, package, part, alt, fill.svg_part.as_deref());
    } else {
        page.add_unshown(crate::unshown::UnshownKind::Picture, 1);
    }
    let (item, text_rect, transform) = build(paint);
    let Some(item) = crate::render::shape::non_empty(item) else {
        if let Some((part, _)) = &resolved {
            note_undrawn(page, package, part, alt, fill.svg_part.as_deref());
        }
        return (None, text_rect, transform);
    };
    if let Some((part, picture)) = resolved {
        note_drawn(
            page,
            package,
            part,
            picture.images(),
            alt,
            fill.svg_part.as_deref(),
        );
    }
    (Some(item), text_rect, transform)
}

/// A decoded raster as raw samples with a soft mask when it is not opaque.
fn raster_stream(
    document: &mut Document,
    image: &RgbaImage,
    treatment: &PictureTreatment,
) -> lopdf::ObjectId {
    let (width, height) = (image.width(), image.height());
    let mut rgba = image.as_raw().clone();
    if !treatment.is_identity() {
        apply_treatment(&mut rgba, treatment);
    }
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    let mut alpha = Vec::with_capacity(rgba.len() / 4);
    let mut opaque = true;
    for pixel in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&pixel[..3]);
        alpha.push(pixel[3]);
        opaque &= pixel[3] == 255;
    }
    let mut entries = draw::image_base(width, height);
    entries.push(("ColorSpace", draw::name("DeviceRGB")));
    if !opaque {
        let mask_entries = draw::image_base(width, height)
            .into_iter()
            .chain([("ColorSpace", draw::name("DeviceGray"))])
            .collect::<Vec<_>>();
        let mask = draw::stream(document, Dictionary::from_iter(mask_entries), &alpha);
        entries.push(("SMask", Object::Reference(mask)));
    }
    draw::stream(document, Dictionary::from_iter(entries), &rgb)
}

/// A unit share as an eight-bit channel.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the share is clamped to 0..=1 before scaling to 0..=255"
)]
fn channel(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Apply the colour and alpha treatment to RGBA samples.
fn apply_treatment(rgba: &mut [u8], treatment: &PictureTreatment) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let mut rgb = [
            f64::from(pixel[0]) / 255.0,
            f64::from(pixel[1]) / 255.0,
            f64::from(pixel[2]) / 255.0,
        ];
        let mut alpha = f64::from(pixel[3]) / 255.0;
        if let Some(change) = &treatment.change
            && rgb
                .iter()
                .zip(&change.from.colour)
                .all(|(channel, from)| (*channel - from).abs() <= 1.0 / 255.0)
        {
            rgb = change.to.colour;
            if change.use_alpha {
                alpha = change.to.alpha;
            }
        }
        if let Some(bright) = treatment.brightness {
            for channel in &mut rgb {
                *channel = (*channel + bright).clamp(0.0, 1.0);
            }
        }
        if let Some(contrast) = treatment.contrast {
            for channel in &mut rgb {
                *channel = ((*channel - 0.5) * (1.0 + contrast) + 0.5).clamp(0.0, 1.0);
            }
        }
        if treatment.greyscale || treatment.bi_level.is_some() || treatment.duotone.is_some() {
            let luma = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            if let Some(threshold) = treatment.bi_level {
                let level = if luma >= threshold { 1.0 } else { 0.0 };
                rgb = [level; 3];
            } else if let Some([dark, light]) = &treatment.duotone {
                for (channel, (dark, light)) in
                    rgb.iter_mut().zip(dark.colour.iter().zip(&light.colour))
                {
                    *channel = dark * (1.0 - luma) + light * luma;
                }
            } else {
                rgb = [luma; 3];
            }
        }
        if let Some(threshold) = treatment.alpha_bi_level {
            alpha = if alpha >= threshold { 1.0 } else { 0.0 };
        }
        if treatment.alpha_invert {
            alpha = 1.0 - alpha;
        }
        if treatment.alpha_ceiling && alpha > 0.0 {
            alpha = 1.0;
        }
        if treatment.alpha_floor && alpha < 1.0 {
            alpha = 0.0;
        }
        if let Some(off) = treatment.alpha_off {
            alpha = (alpha + off).clamp(0.0, 1.0);
        }
        if let Some(replace) = treatment.alpha_replace {
            alpha = replace.clamp(0.0, 1.0);
        }
        for (sample, value) in pixel.iter_mut().zip(rgb.into_iter().chain([alpha])) {
            *sample = channel(value);
        }
    }
}
