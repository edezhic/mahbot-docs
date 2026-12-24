//! The one picture-format list: what a picture's bytes are, whether this crate decodes them, and
//! the raster they decode to.
//!
//! Both halves ask this module: the reading delivers a picture this module decodes, and the page
//! draws one. A format the bytes name and no decoder here reads is named and never guessed at from
//! the file name; a metafile or an SVG is drawn only through the raster it carries.

use std::io::Cursor;

use image::{ImageDecoder as _, ImageEncoder as _, RgbaImage};

use crate::vocabulary::vocabulary;

/// What a picture's bytes are, read from the bytes rather than from the file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Png,
    Jpeg,
    Webp,
    Gif,
    Bmp,
    Tiff,
    Ico,
    Svg,
    Emf,
    Wmf,
    Pict,
    Heic,
    Avif,
    Tga,
    Unknown,
}

impl Format {
    /// The extension a file of this format carries.
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Svg => "svg",
            Self::Emf => "emf",
            Self::Wmf => "wmf",
            Self::Pict => "pict",
            Self::Heic => "heic",
            Self::Avif => "avif",
            Self::Tga => "tga",
            Self::Unknown => "bin",
        }
    }

    /// The format a file name's extension claims, for naming a part whose bytes name none.
    pub(crate) fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" | "jfif" => Self::Jpeg,
            "webp" => Self::Webp,
            "gif" => Self::Gif,
            "bmp" | "dib" => Self::Bmp,
            "tif" | "tiff" => Self::Tiff,
            "ico" => Self::Ico,
            "svg" => Self::Svg,
            "emf" => Self::Emf,
            "wmf" => Self::Wmf,
            "pict" => Self::Pict,
            "heic" | "heif" => Self::Heic,
            "avif" => Self::Avif,
            "tga" => Self::Tga,
            _ => return None,
        })
    }

    /// The format `name`'s extension claims, when it names one.
    pub(crate) fn of_name(name: &str) -> Option<Self> {
        let extension = std::path::Path::new(name).extension()?.to_str()?;
        Self::from_extension(extension)
    }

    /// Whether a decoder here turns the bytes into pixels.
    pub(crate) fn decodable(self) -> bool {
        matches!(
            self,
            Self::Png | Self::Jpeg | Self::Webp | Self::Gif | Self::Bmp | Self::Tiff | Self::Ico
        )
    }

    /// Whether the bytes are a vector drawing rather than pixels.
    pub(crate) fn drawing(self) -> bool {
        matches!(self, Self::Svg | Self::Emf | Self::Wmf | Self::Pict)
    }

    /// What the bytes make of the part, before its name is consulted.
    pub(crate) fn kind(self) -> Kind {
        if self.decodable() {
            Kind::Raster(self)
        } else if self.drawing() {
            Kind::Drawing(self)
        } else if matches!(self, Self::Heic | Self::Avif | Self::Tga) {
            Kind::Undecodable(self)
        } else {
            Kind::Unrecognised
        }
    }

    /// Whether the reading delivers the bytes as they stand: the formats whose own extension a
    /// caller can open without this crate transcoding them.
    pub(crate) fn verbatim(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::Webp)
    }

    /// The image crate's format for the formats it decodes.
    fn image_format(self) -> Option<image::ImageFormat> {
        Some(match self {
            Self::Png => image::ImageFormat::Png,
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::Webp => image::ImageFormat::WebP,
            Self::Gif => image::ImageFormat::Gif,
            Self::Bmp => image::ImageFormat::Bmp,
            Self::Tiff => image::ImageFormat::Tiff,
            Self::Ico => image::ImageFormat::Ico,
            _ => return None,
        })
    }
}

/// Whether the bytes open an XML document, so a media walk reads the whole part to recognise an
/// SVG whose prologue outruns the sniff head.
pub(crate) fn xml_start(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    skip_space(bytes).starts_with(b"<")
}

/// Whether `name` carries one of the formats the reading delivers verbatim.
pub(crate) fn is_verbatim_name(name: &str) -> bool {
    Format::of_name(name).is_some_and(Format::verbatim)
}

/// Whether `name` carries one of the vector drawing formats.
pub(crate) fn is_drawing_name(name: &str) -> bool {
    Format::of_name(name).is_some_and(Format::drawing)
}

/// Whether `name` carries a picture format this module names.
pub(crate) fn is_picture_name(name: &str) -> bool {
    Format::of_name(name).is_some()
}

/// What a part's bytes make of it, before its name is consulted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A raster this crate decodes: the reading delivers it and the page draws it.
    Raster(Format),
    /// A vector drawing: named, and drawn only through the raster it carries.
    Drawing(Format),
    /// A picture format with no decoder here: named, never guessed at from its name.
    Undecodable(Format),
    /// Not a picture by its bytes: the name decides what the part is.
    Unrecognised,
}

/// What a picture's bytes are, from its first bytes.
pub(crate) fn sniff(bytes: &[u8]) -> Format {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Format::Png;
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Format::Jpeg;
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Format::Webp;
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Format::Gif;
    }
    if bytes.starts_with(b"BM") || dib_header(bytes).is_some() {
        return Format::Bmp;
    }
    if bytes.len() >= 8 && ((&bytes[..4] == b"II*\0") || (&bytes[..4] == b"MM\0*")) {
        return Format::Tiff;
    }
    if bytes.len() >= 6 && bytes[..4] == [0, 0, 1, 0] {
        return Format::Ico;
    }
    if bytes.len() >= 44 && bytes[40..44] == *b" EMF" {
        return Format::Emf;
    }
    if bytes.len() >= 4 && bytes[..4] == [0xd7, 0xcd, 0xc6, 0x9a] {
        return Format::Wmf;
    }
    if bytes.len() >= 4 && bytes[..4] == [1, 0, 9, 0] {
        return Format::Wmf;
    }
    if pict_magic(bytes) {
        return Format::Pict;
    }
    if bytes.ends_with(b"TRUEVISION-XFILE.\0") {
        return Format::Tga;
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if matches!(
            brand,
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
        ) {
            return Format::Heic;
        }
        if matches!(brand, b"avif" | b"avis") {
            return Format::Avif;
        }
    }
    if svg_text(bytes) {
        return Format::Svg;
    }
    Format::Unknown
}

/// A bare device-independent bitmap's header fields, read from the header bytes alone.
struct Dib {
    header_size: usize,
    palette: usize,
    width: i64,
    height: i64,
    bit_count: u16,
    compression: u32,
}

impl Dib {
    /// The byte after the header, palette and any bitfield masks a 40-byte header puts outside itself.
    fn data_start(&self) -> Option<usize> {
        let start = self.header_size.checked_add(self.palette)?;
        if self.compression == 3 && self.header_size == 40 {
            start.checked_add(12)
        } else {
            Some(start)
        }
    }

    /// Whether `bytes` holds the palette and pixel data this header states.
    fn complete(&self, bytes: &[u8]) -> bool {
        let Some(start) = self.data_start() else {
            return false;
        };
        if bytes.len() < start {
            return false;
        }
        match self.compression {
            0 | 3 => {
                let Some(bits) = self
                    .width
                    .unsigned_abs()
                    .checked_mul(u64::from(self.bit_count))
                else {
                    return false;
                };
                let Some(stride) = bits.checked_add(31).map(|bits| bits / 32 * 4) else {
                    return false;
                };
                let Some(pixels) = stride.checked_mul(self.height.unsigned_abs()) else {
                    return false;
                };
                let Ok(start) = u64::try_from(start) else {
                    return false;
                };
                let Some(total) = start.checked_add(pixels) else {
                    return false;
                };
                u64::try_from(bytes.len()).is_ok_and(|len| len >= total)
            }
            1 | 2 => bytes.len() >= start.saturating_add(4),
            _ => false,
        }
    }
}

/// Parse a bare device-independent bitmap's header from its first header fields, with the palette
/// and pixel extent it states.
fn dib_header(bytes: &[u8]) -> Option<Dib> {
    let size = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?);
    let header_size = usize::try_from(size).ok()?;
    if size != 12 && !matches!(size, 40 | 52 | 56 | 108 | 124) {
        return None;
    }
    let header = bytes.get(..header_size)?;
    let (width, height, planes, bit_count, compression) = if size == 12 {
        (
            i64::from(u16::from_le_bytes([header[4], header[5]])),
            i64::from(u16::from_le_bytes([header[6], header[7]])),
            u16::from_le_bytes([header[8], header[9]]),
            u16::from_le_bytes([header[10], header[11]]),
            0_u32,
        )
    } else {
        (
            i64::from(i32::from_le_bytes([
                header[4], header[5], header[6], header[7],
            ])),
            i64::from(i32::from_le_bytes([
                header[8], header[9], header[10], header[11],
            ])),
            u16::from_le_bytes([header[12], header[13]]),
            u16::from_le_bytes([header[14], header[15]]),
            u32::from_le_bytes([header[16], header[17], header[18], header[19]]),
        )
    };
    if width <= 0 || height == 0 || planes != 1 {
        return None;
    }
    let depth = if size == 12 {
        matches!(bit_count, 1 | 4 | 8 | 24)
    } else {
        match compression {
            0 => matches!(bit_count, 1 | 2 | 4 | 8 | 16 | 24 | 32),
            1 => bit_count == 8,
            2 => bit_count == 4,
            3 => matches!(bit_count, 16 | 32),
            _ => false,
        }
    };
    if !depth {
        return None;
    }
    let palette = if size == 12 {
        if bit_count <= 8 {
            (1_usize << bit_count) * 3
        } else {
            0
        }
    } else {
        let used = u32::from_le_bytes([header[32], header[33], header[34], header[35]]);
        let entries = if used != 0 {
            usize::try_from(used).ok()?
        } else if bit_count <= 8 {
            1_usize << bit_count
        } else {
            0
        };
        entries.checked_mul(4)?
    };
    Some(Dib {
        header_size,
        palette,
        width,
        height,
        bit_count,
        compression,
    })
}

/// Whether the bytes open a PICT: a v2 version pair (`0x0011 0x02ff`), or a v1 version opcode
/// (`0x1101`) followed by the picture data and its end opcode, after the 512-byte header or the
/// 10-byte headerless picture record.
fn pict_magic(bytes: &[u8]) -> bool {
    let v2 = |at: usize| bytes.get(at..at + 4) == Some(&[0x00, 0x11, 0x02, 0xff]);
    let v1 =
        |at: usize| bytes.get(at..at + 2) == Some(&[0x11, 0x01]) && bytes.ends_with(&[0x00, 0xff]);
    v2(522) || v2(10) || v1(522) || v1(10)
}

/// Whether the bytes are SVG text: an XML prologue, comment or doctype followed by a root `<svg`
/// element.
fn svg_text(bytes: &[u8]) -> bool {
    let limit = vocabulary().reading.picture_svg_prologue_max_bytes;
    let bytes = &bytes[..bytes.len().min(limit)];
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let mut rest = bytes;
    loop {
        rest = skip_space(rest);
        if rest.starts_with(b"<?") {
            let Some(end) = find_bytes(rest, b"?>") else {
                return false;
            };
            rest = &rest[end + 2..];
        } else if rest.starts_with(b"<!--") {
            let Some(end) = find_bytes(rest, b"-->") else {
                return false;
            };
            rest = &rest[end + 3..];
        } else if rest.starts_with(b"<!") {
            let Some(end) = declaration_end(rest) else {
                return false;
            };
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    let Some(tag) = rest.strip_prefix(b"<") else {
        return false;
    };
    let end = tag
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/'))
        .unwrap_or(tag.len());
    let name = &tag[..end];
    name.rsplit(|byte| *byte == b':')
        .next()
        .is_some_and(|local| local.eq_ignore_ascii_case(b"svg"))
}

fn skip_space(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    &bytes[start..]
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The offset of the `>` closing an XML declaration or doctype, honouring quotes and an internal
/// subset's brackets.
fn declaration_end(bytes: &[u8]) -> Option<usize> {
    let mut quote = None;
    let mut brackets = 0_usize;
    for (at, byte) in bytes.iter().enumerate() {
        if let Some(open) = quote {
            if *byte == open {
                quote = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' => quote = Some(*byte),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'>' if brackets == 0 => return Some(at),
            _ => {}
        }
    }
    None
}

/// A picture decoded to its pixels.
#[derive(Debug)]
pub(crate) struct Decoded {
    /// The primary image, in RGBA.
    pub(crate) image: RgbaImage,
    /// How many images the part carries: animation frames, pages or sizes.
    pub(crate) images: usize,
}

/// Why a picture did not decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// No decoder here reads the format.
    Unsupported,
    /// The raster envelope bound refused it.
    Oversized,
    /// The bytes did not decode.
    Failed,
}

/// The raster envelope a picture's own bytes must fit: its width and height bounds and the bytes
/// its RGBA samples may claim.
fn envelope() -> (u32, u64) {
    let reading = &vocabulary().reading;
    (
        reading.raster_decode_max_dimension_px,
        reading.raster_decode_max_alloc_bytes,
    )
}

/// Check a picture's stated pixel size against the raster envelope.
fn check_size(width: u32, height: u32, max_dim: u32, max_alloc: u64) -> Result<(), DecodeError> {
    if width == 0 || height == 0 {
        return Err(DecodeError::Failed);
    }
    if width > max_dim || height > max_dim {
        return Err(DecodeError::Oversized);
    }
    if u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4)
        > max_alloc
    {
        return Err(DecodeError::Oversized);
    }
    Ok(())
}

/// Decode a picture's primary image, bounded by the vocabulary's raster envelope. A format with no
/// decoder here is [`DecodeError::Unsupported`], never guessed at from its name.
pub(crate) fn decode(bytes: &[u8]) -> Result<Decoded, DecodeError> {
    decode_within(bytes, u64::MAX)
}

/// Check a verbatim picture's stated dimensions against the raster envelope without decoding its
/// samples: a verbatim picture is delivered as its own bytes, and still must obey the bound.
pub(crate) fn check_dimensions(bytes: &[u8], format: Format) -> Result<(), DecodeError> {
    let image_format = match format {
        Format::Png => image::ImageFormat::Png,
        Format::Jpeg => image::ImageFormat::Jpeg,
        Format::Webp => image::ImageFormat::WebP,
        _ => return Err(DecodeError::Unsupported),
    };
    let (max_dim, max_alloc) = envelope();
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image_format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(max_dim);
    limits.max_image_height = Some(max_dim);
    limits.max_alloc = Some(max_alloc);
    reader.limits(limits);
    let dimensions = reader.into_dimensions().map_err(|error| classify(&error))?;
    check_size(dimensions.0, dimensions.1, max_dim, max_alloc)
}

/// Decode a picture's primary image only when its RGBA samples fit `budget` bytes as well as the
/// raster envelope.
pub(crate) fn decode_within(bytes: &[u8], budget: u64) -> Result<Decoded, DecodeError> {
    let format = sniff(bytes);
    let Some(image_format) = format.image_format() else {
        return Err(DecodeError::Unsupported);
    };
    let (max_dim, max_alloc) = envelope();
    let max_bytes = max_alloc.min(budget);
    // A bare DIB has no file header: the BMP decoder reads it from its first header byte.
    if format == Format::Bmp && !bytes.starts_with(b"BM") {
        return decode_dib(bytes, max_dim, max_bytes);
    }
    // A PNG whose chunk CRCs are stale is decoded from the repaired copy, as the PDF writer does.
    let repaired = (format == Format::Png)
        .then(|| crate::writing::image::rechecksummed(bytes))
        .flatten();
    let source = repaired.as_deref().unwrap_or(bytes);
    let mut reader = image::ImageReader::with_format(Cursor::new(source), image_format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(max_dim);
    limits.max_image_height = Some(max_dim);
    limits.max_alloc = Some(max_bytes);
    reader.limits(limits.clone());
    let dimensions = reader.into_dimensions().map_err(|error| classify(&error))?;
    check_size(dimensions.0, dimensions.1, max_dim, max_bytes)?;
    let mut reader = image::ImageReader::with_format(Cursor::new(source), image_format);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|error| classify(&error))?
        .to_rgba8();
    check_size(image.width(), image.height(), max_dim, max_bytes)?;
    Ok(Decoded {
        image,
        images: count_images(bytes, format).max(1),
    })
}

/// Decode a bare DIB (no `BM` file header) through the BMP decoder's own entry point.
fn decode_dib(bytes: &[u8], max_dim: u32, max_bytes: u64) -> Result<Decoded, DecodeError> {
    let decoder = image::codecs::bmp::BmpDecoder::new_without_file_header(Cursor::new(bytes))
        .map_err(|error| classify(&error))?;
    let (width, height) = decoder.dimensions();
    check_size(width, height, max_dim, max_bytes)?;
    let image = image::DynamicImage::from_decoder(decoder)
        .map_err(|error| classify(&error))?
        .to_rgba8();
    Ok(Decoded { image, images: 1 })
}

/// Classify an image crate error as the reason a caller names.
fn classify(error: &image::ImageError) -> DecodeError {
    match error {
        image::ImageError::Limits(_) => DecodeError::Oversized,
        image::ImageError::Unsupported(_) => DecodeError::Unsupported,
        _ => DecodeError::Failed,
    }
}

/// How many images a part carries: animation frames, pages or sizes. The primary image is the one
/// the decoder reads; this counts the rest so they are named rather than silently dropped.
pub(crate) fn image_count(bytes: &[u8]) -> usize {
    let format = sniff(bytes);
    count_images(bytes, format).max(1)
}

fn count_images(bytes: &[u8], format: Format) -> usize {
    match format {
        Format::Gif => gif_frames(bytes),
        Format::Tiff => tiff_pages(bytes),
        Format::Ico => ico_entries(bytes),
        Format::Webp => webp_frames(bytes),
        _ => 1,
    }
}

/// The image descriptors a GIF carries, counted by walking its blocks.
fn gif_frames(bytes: &[u8]) -> usize {
    let mut offset = 13_usize;
    let Some(packed) = bytes.get(10) else {
        return 1;
    };
    if packed & 0x80 != 0 {
        offset += 3 * (1_usize << ((packed & 0x07) + 1));
    }
    let mut frames = 0_usize;
    while offset < bytes.len() {
        match bytes[offset] {
            0x21 => {
                offset += 2;
                while offset < bytes.len() {
                    let size = bytes[offset] as usize;
                    offset += 1;
                    if size == 0 {
                        break;
                    }
                    offset += size;
                }
            }
            0x2c => {
                frames += 1;
                let Some(packed) = bytes.get(offset + 9) else {
                    break;
                };
                offset += 10;
                if packed & 0x80 != 0 {
                    offset += 3 * (1_usize << ((packed & 0x07) + 1));
                }
                offset += 1;
                while offset < bytes.len() {
                    let size = bytes[offset] as usize;
                    offset += 1;
                    if size == 0 {
                        break;
                    }
                    offset += size;
                }
            }
            _ => break,
        }
    }
    frames.max(1)
}

/// The pages a TIFF's image file directory chain carries.
fn tiff_pages(bytes: &[u8]) -> usize {
    let big = bytes.starts_with(b"MM");
    let word = |at: usize| -> Option<u32> {
        let raw = bytes.get(at..at.checked_add(4)?)?;
        Some(if big {
            u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])
        } else {
            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
        })
    };
    let half = |at: usize| -> Option<u16> {
        let raw = bytes.get(at..at.checked_add(2)?)?;
        Some(if big {
            u16::from_be_bytes([raw[0], raw[1]])
        } else {
            u16::from_le_bytes([raw[0], raw[1]])
        })
    };
    let mut offset = word(4).unwrap_or(0) as usize;
    let mut pages = 0_usize;
    let max = vocabulary().reading.picture_tiff_pages_max;
    while offset != 0 && pages < max {
        let Some(entries) = half(offset) else {
            break;
        };
        let entries = usize::from(entries);
        let next = offset + 2 + entries * 12;
        let Some(next) = word(next) else {
            pages += 1;
            break;
        };
        pages += 1;
        offset = next as usize;
    }
    pages.max(1)
}

/// The entries an icon directory carries.
fn ico_entries(bytes: &[u8]) -> usize {
    let Some(count) = bytes.get(4..6) else {
        return 1;
    };
    usize::from(u16::from_le_bytes([count[0], count[1]])).max(1)
}

/// The animation frames a WebP carries: its `ANMF` chunks, or one still image.
fn webp_frames(bytes: &[u8]) -> usize {
    let mut offset = 12_usize;
    let mut frames = 0_usize;
    while offset + 8 <= bytes.len() {
        let size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        if &bytes[offset..offset + 4] == b"ANMF" {
            frames += 1;
        }
        offset = offset.saturating_add(8).saturating_add(size + (size & 1));
    }
    frames.max(1)
}

/// Encode a decoded raster as PNG, for a reading that delivers a format as a file a caller can
/// open.
pub(crate) fn encode_png(image: &RgbaImage) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(bytes)
}

/// The raster a metafile record carries when a record is itself a bitmap, as bytes a decoder reads:
/// a BMP file, or a PNG or JPEG the record carries as its DIB. A metafile with none answers `None`,
/// and the caller names it as not drawn.
pub(crate) fn metafile_bitmap(bytes: &[u8], format: Format) -> Option<Vec<u8>> {
    match format {
        Format::Emf => emf_bitmap(bytes),
        Format::Wmf => wmf_bitmap(bytes),
        _ => None,
    }
}

/// The first bitmap record an EMF carries, as a BMP file.
fn emf_bitmap(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut offset = 0_usize;
    while offset + 8 <= bytes.len() {
        let record_type = u32::from_le_bytes(bytes[offset..offset + 4].try_into().ok()?);
        let record_size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?);
        let size = usize::try_from(record_size).ok()?;
        if size < 8 || offset.saturating_add(size) > bytes.len() {
            break;
        }
        // EMR_STRETCHDIBITS (81), EMR_SETDIBITSTODEVICE (80) and EMR_BITBLT (76) carry a DIB at
        // their own offsets; the two offsets name the header and the bits inside the record.
        let (off_bmi, cb_bmi, off_bits, cb_bits) = match record_type {
            80 | 81 => {
                let at = offset;
                (
                    u32::from_le_bytes(bytes.get(at + 48..at + 52)?.try_into().ok()?),
                    u32::from_le_bytes(bytes.get(at + 52..at + 56)?.try_into().ok()?),
                    u32::from_le_bytes(bytes.get(at + 56..at + 60)?.try_into().ok()?),
                    u32::from_le_bytes(bytes.get(at + 60..at + 64)?.try_into().ok()?),
                )
            }
            76 => {
                let at = offset;
                (
                    u32::from_le_bytes(bytes.get(at + 84..at + 88)?.try_into().ok()?),
                    u32::from_le_bytes(bytes.get(at + 88..at + 92)?.try_into().ok()?),
                    u32::from_le_bytes(bytes.get(at + 92..at + 96)?.try_into().ok()?),
                    u32::from_le_bytes(bytes.get(at + 96..at + 100)?.try_into().ok()?),
                )
            }
            _ => (0, 0, 0, 0),
        };
        if cb_bmi > 0 && cb_bits > 0 {
            let bmi_start = offset.checked_add(off_bmi as usize)?;
            let bits_start = offset.checked_add(off_bits as usize)?;
            let bmi_end = bmi_start.checked_add(cb_bmi as usize)?;
            let bits_end = bits_start.checked_add(cb_bits as usize)?;
            if bits_end <= bytes.len() && bmi_end <= bytes.len() && bmi_start < bmi_end {
                let dib_end = if bits_start >= bmi_end {
                    bits_start
                } else {
                    bmi_end
                };
                let dib = &bytes[bmi_start..dib_end];
                let bits = &bytes[bits_start..bits_end];
                return Some(bmp_file(dib, bits));
            }
        }
        offset = offset.checked_add(size)?;
        if record_type == 14 {
            break;
        }
    }
    None
}

/// The first bitmap record a WMF carries, as bytes a decoder reads.
fn wmf_bitmap(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut offset = if bytes.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) {
        22_usize
    } else {
        0
    };
    offset += 18;
    while offset + 6 <= bytes.len() {
        let words = u32::from_le_bytes(bytes[offset..offset + 4].try_into().ok()?);
        let function = u16::from_le_bytes(bytes[offset + 4..offset + 6].try_into().ok()?);
        let size = (words as usize).checked_mul(2)?;
        if size < 6 || offset.saturating_add(size) > bytes.len() {
            break;
        }
        let dib_offset = match function {
            0x0f43 => Some(28), // META_STRETCHDIB
            0x0b41 => Some(26), // META_DIBSTRETCHBLT
            0x0940 => Some(22), // META_DIBBITBLT
            0x0d33 => Some(24), // META_SETDIBTODEV
            _ => None,
        };
        if let Some(at) = dib_offset
            && offset + at <= offset + size
            && let Some(bitmap) = bitmap_from_dib_tail(&bytes[offset + at..offset + size])
        {
            return Some(bitmap);
        }
        offset = offset.checked_add(size)?;
    }
    None
}

/// A bitmap record's DIB tail as a file the image decoder reads: a PNG or JPEG carried as the DIB,
/// or a DIB header, its palette and its bits wrapped in a BMP file header.
fn bitmap_from_dib_tail(tail: &[u8]) -> Option<Vec<u8>> {
    if matches!(sniff(tail), Format::Png | Format::Jpeg) {
        return Some(tail.to_vec());
    }
    let dib = dib_header(tail).filter(|dib| dib.complete(tail))?;
    let start = dib.data_start()?;
    Some(bmp_file(&tail[..start], &tail[start..]))
}

/// A BMP file wrapping a DIB header and its bits.
fn bmp_file(dib: &[u8], bits: &[u8]) -> Vec<u8> {
    let offset = 14_u32.saturating_add(u32::try_from(dib.len()).unwrap_or(u32::MAX));
    let size = offset.saturating_add(u32::try_from(bits.len()).unwrap_or(u32::MAX));
    let mut file = Vec::with_capacity(size as usize);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&size.to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&offset.to_le_bytes());
    file.extend_from_slice(dib);
    file.extend_from_slice(bits);
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::build;

    #[test]
    fn each_raster_format_is_decoded_from_its_bytes() {
        for (bytes, format, images) in [
            (build::png(), Format::Png, 1),
            (build::jpeg(), Format::Jpeg, 1),
            (build::webp_picture(), Format::Webp, 1),
            (build::gif(), Format::Gif, 1),
            (build::animated_gif(), Format::Gif, 2),
            (build::animated_webp(), Format::Webp, 2),
            (build::bmp(), Format::Bmp, 1),
            (build::tiff(), Format::Tiff, 1),
            (build::ico(), Format::Ico, 1),
        ] {
            assert_eq!(sniff(&bytes), format);
            let decoded =
                decode(&bytes).unwrap_or_else(|error| panic!("{format:?} decodes: {error:?}"));
            assert_eq!((decoded.image.width(), decoded.image.height()), (4, 2));
            assert_eq!(decoded.images, images, "{format:?}");
        }
    }

    #[test]
    fn a_metafile_carries_its_bitmap_and_a_drawing_without_one_answers_none() {
        for (metafile, format) in [
            (build::emf_with_bitmap(), Format::Emf),
            (build::emf_setdibitstodevice(), Format::Emf),
            (build::wmf_with_bitmap(), Format::Wmf),
        ] {
            assert_eq!(sniff(&metafile), format);
            let bitmap = metafile_bitmap(&metafile, format).expect("a bitmap record");
            assert_eq!(sniff(&bitmap), Format::Bmp);
            assert_eq!(decode(&bitmap).expect("decodes").image.dimensions(), (4, 2));
        }
        assert_eq!(metafile_bitmap(&build::svg(), Format::Svg), None);
        assert_eq!(metafile_bitmap(&build::svg(), Format::Emf), None);
    }

    #[test]
    fn a_wmf_bitmap_preview_keeps_the_format_it_carries() {
        let png = build::png();
        let bitmap =
            metafile_bitmap(&build::wmf_with_png_bitmap(), Format::Wmf).expect("a bitmap record");
        assert_eq!(sniff(&bitmap), Format::Png);
        assert_eq!(bitmap, png);
    }

    #[test]
    fn an_os2_core_header_dib_is_decoded_without_panicking() {
        let dib = build::os2_dib();
        assert_eq!(sniff(&dib), Format::Bmp);
        assert_eq!(decode(&dib).expect("decodes").image.dimensions(), (4, 2));
        assert_eq!(sniff(&[12, 0, 0, 0]), Format::Unknown);
    }

    #[test]
    fn a_bare_dib_is_recognised_from_its_header_and_requires_its_pixels() {
        let info_dib = |width: i32, height: i32, bit_count: u16, compression: u32| {
            let mut dib = 40_u32.to_le_bytes().to_vec();
            dib.extend_from_slice(&width.to_le_bytes());
            dib.extend_from_slice(&height.to_le_bytes());
            dib.extend_from_slice(&1_u16.to_le_bytes());
            dib.extend_from_slice(&bit_count.to_le_bytes());
            dib.extend_from_slice(&compression.to_le_bytes());
            dib.resize(40, 0);
            dib
        };
        let mut large = info_dib(64, 64, 24, 0);
        large.resize(40 + 64 * 3 * 64, 0);
        assert_eq!(sniff(&large[..1024]), Format::Bmp);
        assert_eq!(
            decode(&large).expect("decodes").image.dimensions(),
            (64, 64)
        );
        assert_eq!(decode(&large[..40]).err(), Some(DecodeError::Failed));
        for compression in [4, 5] {
            assert_eq!(sniff(&info_dib(1, 1, 24, compression)), Format::Unknown);
        }
        let mut rle = info_dib(1, 1, 8, 1);
        rle.resize(40 + 1024 + 1, 0);
        assert_eq!(decode(&rle).err(), Some(DecodeError::Failed));
    }

    #[test]
    fn a_format_no_decoder_reads_is_named_not_guessed() {
        let heic = b"\0\0\0\x18ftypheic\0\0\0\0heic";
        assert_eq!(sniff(heic), Format::Heic);
        assert_eq!(decode(heic).err(), Some(DecodeError::Unsupported));
        assert_eq!(sniff(&build::svg()), Format::Svg);
        assert_eq!(decode(&build::svg()).err(), Some(DecodeError::Unsupported));
    }

    #[test]
    fn svg_is_recognised_after_a_comment_doctype_or_long_prologue() {
        for prologue in [
            b"<!-- a comment --><svg xmlns=\"http://www.w3.org/2000/svg\"/>".as_slice(),
            b"<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\"><svg/>".as_slice(),
        ] {
            assert_eq!(sniff(prologue), Format::Svg);
        }
        let mut long = b"<?xml version=\"1.0\"?>".to_vec();
        long.extend(std::iter::repeat_n(b' ', 2048));
        long.extend_from_slice(b"<!-- comment --><svg/>");
        assert_eq!(sniff(&long), Format::Svg);
    }

    #[test]
    fn decoding_checks_the_decoded_sample_budget_before_allocating() {
        let bytes = build::png();
        let (width, height) = (4_u64, 2_u64);
        assert!(decode_within(&bytes, width * height * 4).is_ok());
        assert_eq!(
            decode_within(&bytes, width * height * 4 - 1).err(),
            Some(DecodeError::Oversized)
        );
    }

    #[test]
    fn pict_is_recognised_from_its_header_or_headerless_signature() {
        let headerless = |version: &[u8]| {
            let mut bytes = vec![0_u8; 10];
            bytes.extend_from_slice(version);
            bytes
        };
        let mut headered = vec![0_u8; 522];
        headered.extend_from_slice(&[0x00, 0x11, 0x02, 0xff]);
        assert_eq!(sniff(&headered), Format::Pict);
        assert_eq!(sniff(&headerless(&[0x00, 0x11, 0x02, 0xff])), Format::Pict);
        let mut v1 = vec![0_u8; 522];
        v1.extend_from_slice(&[0x11, 0x01, 0x00, 0xff]);
        assert_eq!(sniff(&v1), Format::Pict);
        let mut headerless_v1 = headerless(&[0x11, 0x01]);
        headerless_v1.extend_from_slice(&[0x00, 0xff]);
        assert_eq!(sniff(&headerless_v1), Format::Pict);
        assert_ne!(sniff(&headerless(&[0x11, 0x01])), Format::Pict);
    }

    #[test]
    fn tga_is_named_from_its_footer_or_extension() {
        let mut tga = vec![0_u8; 18];
        tga.extend_from_slice(b"TRUEVISION-XFILE.\0");
        assert_eq!(sniff(&tga), Format::Tga);
        assert_eq!(Format::Tga.kind(), Kind::Undecodable(Format::Tga));
        assert_eq!(Format::of_name("picture.tga"), Some(Format::Tga));
    }
}
