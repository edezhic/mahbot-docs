//! What a delivered picture is: the place it sits, the extent, crop, rotation and flip the
//! document states, and the one statement a reading prints for each place.
//!
//! Every Office family records its own placement shapes and hands them here as a [`Placement`];
//! the PDF arm builds the same placement for a page's image. [`statement_line`] states one place
//! in the reading's own answer, naming the delivered picture file so a file can be attributed to
//! its place, and [`block`] gathers the place statements into the reading's picture block.

use std::fmt::Write as _;
use std::io::Cursor;

use image::RgbaImage;

use crate::picture::Format;
use crate::reading::output::note;
use crate::support::mark;
use crate::vocabulary::vocabulary;

/// A picture's crop, as fractions removed from each side: left, top, right, bottom. A statement
/// that cannot be applied is named in `invalid`, and the picture is delivered as the part holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Crop {
    pub(crate) values: Option<[f64; 4]>,
    pub(crate) invalid: bool,
}

impl Crop {
    /// Whether a crop is stated at all, valid or not.
    pub(crate) fn stated(&self) -> bool {
        self.values.is_some() || self.invalid
    }
}

/// A placement's rotation and flip state.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Transform {
    pub(crate) rotation_deg: f64,
    pub(crate) flip_h: bool,
    pub(crate) flip_v: bool,
}

impl Transform {
    /// Whether the transform moves nothing.
    pub(crate) fn identity(&self) -> bool {
        self.rotation_deg == 0.0 && !self.flip_h && !self.flip_v
    }
}

/// Where a picture sits, in its family's own terms.
#[derive(Clone, Debug)]
pub(crate) enum Place {
    Slide { number: usize, position: usize },
    NotesSlide { slide: usize, position: usize },
    SheetCell { sheet: String, cell: String },
    SheetRange { sheet: String, range: String },
    SheetAbsolute { sheet: String },
    Story { story: String, position: usize },
    Page { page: usize, position: usize },
    None,
}

/// The extent the document states: points where it states absolute units, a cell range where a
/// two-cell anchor states one, and never a size invented from a cell span.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extent {
    pub(crate) points: Option<(f64, f64)>,
    pub(crate) cells: Option<String>,
}

/// One picture placement, as the family's walk met it.
#[derive(Clone, Debug)]
pub(crate) struct Placement {
    /// The media part the placement names.
    pub(crate) part: String,
    pub(crate) place: Place,
    pub(crate) extent: Extent,
    pub(crate) crop: Crop,
    pub(crate) transform: Transform,
    /// The PDF page paints only part of the image inside the visible area.
    pub(crate) clipped: bool,
    /// The PDF page's resources name the image but never paint it.
    pub(crate) not_drawn: bool,
}

impl Placement {
    /// A placement of `part` at `place` with no stated extent, crop or transform.
    pub(crate) fn new(part: String, place: Place) -> Self {
        Self {
            part,
            place,
            extent: Extent::default(),
            crop: Crop::default(),
            transform: Transform::default(),
            clipped: false,
            not_drawn: false,
        }
    }

    /// The picture as the part holds it: the placement with its crop and transform cleared.
    pub(crate) fn held(&self) -> Self {
        let mut held = self.clone();
        held.crop = Crop::default();
        held.transform = Transform::default();
        held
    }
}

/// Parse a DrawingML `a:srcRect` crop: `l`, `t`, `r`, `b` in thousandths of a percent.
pub(crate) fn crop_from_src_rect(
    left: Option<&str>,
    top: Option<&str>,
    right: Option<&str>,
    bottom: Option<&str>,
) -> Crop {
    crop_from_attributes([left, top, right, bottom], |text| {
        text.trim()
            .parse::<f64>()
            .ok()
            .map(|value| value / 100_000.0)
    })
}

/// Parse a VML `v:imagedata` crop: `cropleft`, `croptop`, `cropright`, `cropbottom`, as a fraction
/// or a fixed-point share written `32429f`.
pub(crate) fn crop_from_vml(
    left: Option<&str>,
    top: Option<&str>,
    right: Option<&str>,
    bottom: Option<&str>,
) -> Crop {
    crop_from_attributes([left, top, right, bottom], parse_vml_share)
}

/// Parse a VML share: a decimal fraction, or a fixed-point value written with a trailing `f`.
fn parse_vml_share(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Some(fixed) = text.strip_suffix('f') {
        return fixed
            .trim()
            .parse::<f64>()
            .ok()
            .map(|value| value / 65_536.0);
    }
    text.parse::<f64>().ok()
}

/// Parse four crop attributes into one [`Crop`]; a malformed or impossible statement is recorded as
/// invalid rather than silently dropped.
fn crop_from_attributes(
    attributes: [Option<&str>; 4],
    parse: impl Fn(&str) -> Option<f64>,
) -> Crop {
    let mut crop = [0.0, 0.0, 0.0, 0.0];
    let mut stated = false;
    let mut invalid = false;
    for (index, attribute) in attributes.into_iter().enumerate() {
        let Some(text) = attribute else {
            continue;
        };
        stated = true;
        match parse(text) {
            Some(value) if value.is_finite() && (-1.0..=1.0).contains(&value) => {
                crop[index] = value;
            }
            _ => invalid = true,
        }
    }
    if crop[0] + crop[2] >= 1.0 || crop[1] + crop[3] >= 1.0 {
        invalid = true;
    }
    if invalid {
        Crop {
            values: None,
            invalid: true,
        }
    } else if stated && crop.iter().any(|value| *value != 0.0) {
        Crop {
            values: Some(crop),
            invalid: false,
        }
    } else {
        // An all-zero crop, or no crop stated, is no crop.
        Crop::default()
    }
}

/// Parse a DrawingML rotation in 60 000ths of a degree.
pub(crate) fn rotation_from_attr(value: Option<&str>) -> f64 {
    value
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .map_or(0.0, |value| value / 60_000.0)
}

/// Parse a DrawingML flip flag (`1` or `true`).
pub(crate) fn flip_from_attr(value: Option<&str>) -> bool {
    value.is_some_and(|text| matches!(text.trim(), "1" | "true"))
}

/// An extent stated in EMU as points.
pub(crate) fn extent_points(cx: Option<&str>, cy: Option<&str>) -> Option<(f64, f64)> {
    let cx = cx?.trim().parse::<f64>().ok()?;
    let cy = cy?.trim().parse::<f64>().ok()?;
    (cx.is_finite() && cy.is_finite() && cx >= 0.0 && cy >= 0.0)
        .then_some((cx / 12_700.0, cy / 12_700.0))
}

/// A cell address from a 0-based column and row: `A1`.
pub(crate) fn cell_address(column: usize, row: usize) -> String {
    format!("{}{}", crate::support::column_letters(column), row + 1)
}

/// A cell range from two 0-based corners, ordered top-left to bottom-right.
pub(crate) fn cell_range(
    from_column: usize,
    from_row: usize,
    to_column: usize,
    to_row: usize,
) -> String {
    let (c0, c1) = if from_column <= to_column {
        (from_column, to_column)
    } else {
        (to_column, from_column)
    };
    let (r0, r1) = if from_row <= to_row {
        (from_row, to_row)
    } else {
        (to_row, from_row)
    };
    format!("{}:{}", cell_address(c0, r0), cell_address(c1, r1))
}

/// One place's statement: the delivered picture's name, its place and every fact the placement
/// states. A fact the document does not state is left out rather than invented.
pub(crate) fn statement_line(name: &str, placement: &Placement) -> String {
    let place = place_text(&placement.place);
    let mut line = note("picture_line", &[("name", name), ("place", &place)]);
    if let Some((width, height)) = placement.extent.points {
        let width = crate::number::general(width);
        let height = crate::number::general(height);
        let _ = write!(
            &mut line,
            "{}",
            note(
                "picture_extent_points",
                &[("width", &width), ("height", &height)]
            )
        );
    }
    if let Some(range) = &placement.extent.cells {
        let _ = write!(
            &mut line,
            "{}",
            note("picture_extent_cells", &[("range", range)])
        );
    }
    if let Some(values) = placement.crop.values {
        let percentage = |value: f64| crate::number::general(value * 100.0);
        let _ = write!(
            &mut line,
            "{}",
            note(
                "picture_crop",
                &[
                    ("left", &percentage(values[0])),
                    ("top", &percentage(values[1])),
                    ("right", &percentage(values[2])),
                    ("bottom", &percentage(values[3])),
                ]
            )
        );
    }
    if placement.transform.rotation_deg != 0.0 {
        let degrees = crate::number::general(placement.transform.rotation_deg);
        let _ = write!(
            &mut line,
            "{}",
            note("picture_rotation", &[("degrees", &degrees)])
        );
    }
    let direction = match (placement.transform.flip_h, placement.transform.flip_v) {
        (true, true) => Some(mark("picture_flip_both")),
        (true, false) => Some(mark("picture_flip_horizontal")),
        (false, true) => Some(mark("picture_flip_vertical")),
        (false, false) => None,
    };
    if let Some(direction) = direction {
        line.push_str(direction);
    }
    if placement.clipped {
        line.push_str(mark("picture_clipped"));
    }
    if placement.not_drawn {
        line.push_str(mark("picture_not_drawn"));
    }
    line
}

/// One place in its family's own terms.
fn place_text(place: &Place) -> String {
    match place {
        Place::Slide { number, position } => note(
            "picture_place_slide",
            &[
                ("slide", &number.to_string()),
                ("position", &position.to_string()),
            ],
        ),
        Place::NotesSlide { slide, position } => note(
            "picture_place_notes_slide",
            &[
                ("slide", &slide.to_string()),
                ("position", &position.to_string()),
            ],
        ),
        Place::SheetCell { sheet, cell } => note(
            "picture_place_sheet_cell",
            &[("sheet", sheet), ("cell", cell)],
        ),
        Place::SheetRange { sheet, range } => note(
            "picture_place_sheet_range",
            &[("sheet", sheet), ("range", range)],
        ),
        Place::SheetAbsolute { sheet } => note("picture_place_sheet_absolute", &[("sheet", sheet)]),
        Place::Story { story, position } => note(
            "picture_place_story",
            &[("story", story), ("position", &position.to_string())],
        ),
        Place::Page { page, position } => note(
            "picture_place_page",
            &[
                ("n", &page.to_string()),
                ("position", &position.to_string()),
            ],
        ),
        Place::None => mark("picture_place_none").to_owned(),
    }
}

/// The reading's picture block, when any place statement exists.
pub(crate) fn block(lines: &[String]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    let header = mark("pictures_header");
    Some(crate::reading::output::text_lines(header, lines))
}

/// Apply a stated crop, flip and rotation to a decoded picture. A crop that cannot be applied
/// leaves the picture whole and answers `false`; rotation and flip are always applied. `None`
/// means the result would exceed the reading's raster bounds, checked before any allocation.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the validated crop fractions map to pixel counts derived from the image's dimensions"
)]
pub(crate) fn transform_image(
    image: RgbaImage,
    crop: &Crop,
    transform: &Transform,
) -> Option<(RgbaImage, bool)> {
    let mut cropped = false;
    let mut image = image;
    if let Some(values) = crop.values
        && let Some((x0, y0, x1, y1)) = crop_rect(image.width(), image.height(), values, true)
    {
        let out_width = (x1 - x0) as u32;
        let out_height = (y1 - y0) as u32;
        if !within_bounds(out_width, out_height) {
            return None;
        }
        let width = i64::from(image.width());
        let height = i64::from(image.height());
        let mut cropped_image = RgbaImage::new(out_width, out_height);
        for y in 0..out_height {
            for x in 0..out_width {
                let source_x = x0 + i64::from(x);
                let source_y = y0 + i64::from(y);
                if (0..width).contains(&source_x) && (0..height).contains(&source_y) {
                    let pixel = *image.get_pixel(source_x as u32, source_y as u32);
                    cropped_image.put_pixel(x, y, pixel);
                }
            }
        }
        image = cropped_image;
        cropped = true;
    }
    if !within_bounds(image.width(), image.height()) {
        return None;
    }
    if transform.flip_h {
        image = image::imageops::flip_horizontal(&image);
    }
    if transform.flip_v {
        image = image::imageops::flip_vertical(&image);
    }
    if transform.rotation_deg != 0.0 {
        image = rotate(&image, transform.rotation_deg)?;
    }
    Some((image, cropped))
}

/// The source rectangle a crop selects, as `(x0, y0, x1, y1)` in pixels. `expand` allows negative
/// shares to pad the picture; without it the shares are clamped to the image. `None` means the
/// crop leaves no pixel.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the fractions map to pixel counts derived from the image's own dimensions"
)]
pub(crate) fn crop_rect(
    width: u32,
    height: u32,
    crop: [f64; 4],
    expand: bool,
) -> Option<(i64, i64, i64, i64)> {
    let width_f = f64::from(width);
    let height_f = f64::from(height);
    let (x0, x1, y0, y1) = if expand {
        (
            (crop[0] * width_f).round() as i64,
            ((1.0 - crop[2]) * width_f).round() as i64,
            (crop[1] * height_f).round() as i64,
            ((1.0 - crop[3]) * height_f).round() as i64,
        )
    } else {
        let clamp = |value: f64| value.clamp(0.0, 1.0);
        (
            (clamp(crop[0]) * width_f).round() as i64,
            ((1.0 - clamp(crop[2])) * width_f).round() as i64,
            (clamp(crop[1]) * height_f).round() as i64,
            ((1.0 - clamp(crop[3])) * height_f).round() as i64,
        )
    };
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// Whether a raster fits the reading's decode envelope.
pub(crate) fn within_bounds(width: u32, height: u32) -> bool {
    let reading = &vocabulary().reading;
    width <= reading.raster_decode_max_dimension_px
        && height <= reading.raster_decode_max_dimension_px
        && u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4)
            <= reading.raster_decode_max_alloc_bytes
}

/// Rotate a picture clockwise by `degrees`, expanding the bounds when the angle is not a right
/// angle.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the bounds are non-negative pixel counts derived from the image's own dimensions"
)]
fn rotate(image: &RgbaImage, degrees: f64) -> Option<RgbaImage> {
    let normalized = degrees.rem_euclid(360.0);
    if (normalized - 90.0).abs() < 1e-9 {
        return within_bounds(image.height(), image.width())
            .then(|| image::imageops::rotate90(image));
    }
    if (normalized - 180.0).abs() < 1e-9 {
        return within_bounds(image.width(), image.height())
            .then(|| image::imageops::rotate180(image));
    }
    if (normalized - 270.0).abs() < 1e-9 {
        return within_bounds(image.height(), image.width())
            .then(|| image::imageops::rotate270(image));
    }
    let width = image.width();
    let height = image.height();
    let (sin, cos) = normalized.to_radians().sin_cos();
    let new_width = (f64::from(width) * cos.abs() + f64::from(height) * sin.abs()).ceil() as u32;
    let new_height = (f64::from(width) * sin.abs() + f64::from(height) * cos.abs()).ceil() as u32;
    if !within_bounds(new_width, new_height) {
        return None;
    }
    let mut out = RgbaImage::new(new_width, new_height);
    let source_x = (f64::from(width) - 1.0) / 2.0;
    let source_y = (f64::from(height) - 1.0) / 2.0;
    let target_x = (f64::from(new_width) - 1.0) / 2.0;
    let target_y = (f64::from(new_height) - 1.0) / 2.0;
    for y in 0..new_height {
        for x in 0..new_width {
            let dx = f64::from(x) - target_x;
            let dy = f64::from(y) - target_y;
            let sx = cos * dx + sin * dy + source_x;
            let sy = -sin * dx + cos * dy + source_y;
            if sx < 0.0 || sy < 0.0 || sx > f64::from(width - 1) || sy > f64::from(height - 1) {
                continue;
            }
            let x0 = sx.floor() as u32;
            let y0 = sy.floor() as u32;
            let x1 = (x0 + 1).min(width - 1);
            let y1 = (y0 + 1).min(height - 1);
            let fx = sx - f64::from(x0);
            let fy = sy - f64::from(y0);
            let mut pixel = [0_u8; 4];
            for (channel, value) in pixel.iter_mut().enumerate() {
                let p00 = f64::from(image.get_pixel(x0, y0)[channel]);
                let p10 = f64::from(image.get_pixel(x1, y0)[channel]);
                let p01 = f64::from(image.get_pixel(x0, y1)[channel]);
                let p11 = f64::from(image.get_pixel(x1, y1)[channel]);
                let top = p00 * (1.0 - fx) + p10 * fx;
                let bottom = p01 * (1.0 - fx) + p11 * fx;
                *value = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
            out.put_pixel(x, y, image::Rgba(pixel));
        }
    }
    Some(out)
}

/// Encode a transformed picture in `format` where this crate can write it, otherwise as PNG.
pub(crate) fn encode_as(image: &RgbaImage, format: Format) -> Option<(Vec<u8>, Format)> {
    if format == Format::Png {
        return crate::picture::encode_png(image).map(|bytes| (bytes, Format::Png));
    }
    if format == Format::Jpeg {
        let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
        let mut bytes = Vec::new();
        let quality = vocabulary().reading.raster_jpeg_quality;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
        if encoder.encode_image(&rgb).is_ok() {
            return Some((bytes, Format::Jpeg));
        }
        return crate::picture::encode_png(image).map(|bytes| (bytes, Format::Png));
    }
    let image_format = match format {
        Format::Webp => Some(image::ImageFormat::WebP),
        Format::Bmp => Some(image::ImageFormat::Bmp),
        Format::Tiff => Some(image::ImageFormat::Tiff),
        Format::Gif => Some(image::ImageFormat::Gif),
        Format::Ico => Some(image::ImageFormat::Ico),
        _ => None,
    };
    if let Some(image_format) = image_format {
        let mut bytes = Vec::new();
        let mut cursor = Cursor::new(&mut bytes);
        if image::DynamicImage::ImageRgba8(image.clone())
            .write_to(&mut cursor, image_format)
            .is_ok()
        {
            return Some((bytes, format));
        }
    }
    crate::picture::encode_png(image).map(|bytes| (bytes, Format::Png))
}
