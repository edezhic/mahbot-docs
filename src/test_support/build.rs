//! The corpus builders: every input document is generated here, in code, by the crate itself.
//! Nothing in this module asks the engine under test for a document.
//!
//! Each builder is the smallest package this crate's reader accepts *and* its edits can rewrite, so
//! a case's difference is the operation's and never a malformed input's. The reader finds a
//! package's family from its one indispensable part and reaches headers, footnotes, sheets and
//! styles through the relationship lists; an edit rewrites one part at a time and refuses a part
//! its relationship list does not name. Every package therefore declares every part it holds in
//! `[Content_Types].xml`, and every relationship points at a part that exists.
//!
//! The PDFs are hand-assembled — numbered objects, offsets and a classic cross-reference table
//! computed as the file is written — because no library here writes one, and the generated corpus must not
//! ask the engine it measures. [`PdfObjects`] is shared with the comparison's own tests for the
//! same reason.
//!
//! Nothing is committed and nothing is written to disk here: each builder returns the file's
//! bytes, and the comparison writes them where the request names them.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read as _, Write as _};

use super::font::{SQUARE_OUTLINE, TALL_OUTLINE};

// ── images ────────────────────────────────────────────────────────────────────────────────────

/// The sample picture's width in pixels: four samples a row is the narrowest image whose row
/// stride is visible in the raw bytes, so `pdf_with_image`'s `DeviceRGB` stream and the PNG both
/// show a transposition if either is written wrong.
const PICTURE_WIDTH: u32 = 4;
/// The sample picture's height in pixels — two rows, so the PDF image is 24 bytes of samples.
const PICTURE_HEIGHT: u32 = 2;

/// The sample picture's samples, row by row, three bytes a pixel: the one picture `png()`,
/// `jpeg()` and `pdf_with_image()` all carry, so a case that compares them compares one picture.
fn picture_samples() -> Vec<u8> {
    [
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 255, 255],
        [0, 0, 0],
        [255, 255, 0],
        [0, 255, 255],
        [255, 0, 255],
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The sample picture's samples with an opaque alpha channel.
fn picture_rgba() -> Vec<u8> {
    picture_samples()
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
        .collect()
}

/// A valid 4×2 RGB PNG, encoded in code: the picture `docx_with_image` embeds and a case hands to
/// `add_image`.
#[must_use]
pub fn png() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &picture_samples(),
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            image::ExtendedColorType::Rgb8,
        )
        .expect("a 4x2 RGB picture is a PNG the encoder accepts");
    bytes
}

/// A one-pixel RGB PNG: the smallest picture a page can hold, so a case that gives each picture a
/// page pays for the page count alone.
#[must_use]
pub fn pixel_png() -> Vec<u8> {
    rgb_png(1, 1, &[255, 255, 255])
}

/// A two-pixel-wide, two-thousand-pixel-tall RGB PNG: at 96 dpi it is 1.5 by 1500 points, taller
/// than a page's 730-point text column. A streaming layout that names no side fits it whole into the
/// column, so only a block that states a side taller than the column draws it past the page's bottom
/// edge — which is what the tall-picture case states.
#[must_use]
pub fn tall_png() -> Vec<u8> {
    let row: Vec<u8> = (0..2).flat_map(|_| [0x20, 0x60, 0xa0]).collect();
    let samples: Vec<u8> = std::iter::repeat_n(row, 2000).flatten().collect();
    rgb_png(2, 2000, &samples)
}

/// A 4096 by 4096 RGB PNG: at four bytes a declared pixel it sits exactly on the comparison's
/// per-image decode limit, and its samples do not compress, so the PDF either engine writes from it is
/// about fifty megabytes — inside the comparison's read limit, and near enough to
/// it that the limit is exercised rather than assumed. The samples must be incompressible for the
/// second half: pdf-lib decodes a PNG and re-deflates its samples rather than carrying the
/// file's own bytes, so a picture of one repeated colour produces a file of a few tens of kilobytes
/// however large it is.
///
/// Measured in a debug build (the figures are machine-dependent): the picture builds in about a
/// second, pdf-lib's own run takes about two, and the crate's own about ten, which is the
/// deflate of fifty megabytes; the crate's file is 50,347,995 bytes. The samples are the same bytes
/// on every run.
#[must_use]
pub fn large_png() -> Vec<u8> {
    /// The picture's side in pixels: 4096 x 4096 x 4 bytes is exactly the comparison's per-image
    /// decode limit.
    const SIDE: usize = 4096;
    rgb_png(SIDE as u32, SIDE as u32, &noise(SIDE * SIDE * 3))
}

/// A grayscale PNG whose decoded RGBA samples fill the render's whole picture-part budget: a
/// picture that costs the budget by itself when a page resolves it.
#[must_use]
pub fn budget_png() -> Vec<u8> {
    let max = crate::vocabulary::vocabulary()
        .render
        .picture_part_bytes_max;
    let side = u32::try_from((max / 4).isqrt()).expect("the picture side fits a pixel count");
    let row = vec![0_u8; side as usize + 1];
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    for _ in 0..side {
        encoder.write_all(&row).expect("a row encodes");
    }
    let idat = encoder.finish().expect("the stream finishes");
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&[8, 0, 0, 0, 0]);
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    for (kind, data) in [(b"IHDR", header), (b"IDAT", idat), (b"IEND", Vec::new())] {
        bytes.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(&data);
        let mut checked = kind.to_vec();
        checked.extend_from_slice(&data);
        bytes.extend_from_slice(&png_crc(&checked).to_be_bytes());
    }
    bytes
}

/// An 800 by 600 RGB PNG of one colour: wider and taller than the create arm's 400 by 374 pixel fit
/// box, so a picture that names no side is scaled down inside it rather than drawn at its own size.
/// One colour, so the produced media part stays a few hundred bytes rather than the fifty megabytes
/// [`large_png`] costs.
#[must_use]
pub fn oversize_png() -> Vec<u8> {
    /// The picture's sides in pixels: both past the fit box's 400 by 374.
    const WIDTH: u32 = 800;
    const HEIGHT: u32 = 600;
    let samples: Vec<u8> =
        std::iter::repeat_n(0x33, WIDTH as usize * HEIGHT as usize * 3).collect();
    rgb_png(WIDTH, HEIGHT, &samples)
}

/// Deterministic noise, from a 32-bit linear congruential generator: samples that do not compress,
/// the same on every run.
fn noise(len: usize) -> Vec<u8> {
    let mut state: u32 = 0x1234_5678;
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        out.push((state >> 24) as u8);
    }
    out
}

/// A zlib stream of stored blocks: the two-byte header, one block per 65,535 bytes with its
/// length and its complement, and the Adler-32 checksum of the data. A stored stream is what the
/// format calls an uncompressed one, and building it is a copy.
fn stored_zlib(data: &[u8]) -> Vec<u8> {
    /// The most bytes one stored block may carry.
    const BLOCK: usize = 65_535;
    let mut out = Vec::with_capacity(data.len() + data.len() / BLOCK * 5 + 6);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut rest = data;
    loop {
        let take = rest.len().min(BLOCK);
        let last = take == rest.len();
        out.push(u8::from(last));
        let length = u16::try_from(take).expect("a stored block's length");
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(&rest[..take]);
        rest = &rest[take..];
        if last {
            break;
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// A PNG of `width` by `height` RGB pixels whose samples are `samples`, row by row, in a stored
/// zlib stream. Encoded by hand rather than through the `image` crate's encoder — [`png`] above uses
/// that — because a stored stream is what makes a picture's own file as large as its samples, which
/// is what [`large_png`] needs, and the `image` encoder offers no way to write one.
#[must_use]
fn rgb_png(width: u32, height: u32, samples: &[u8]) -> Vec<u8> {
    let stride = width as usize * 3;
    // Every row is prefixed by its filter byte, which is zero: no filter.
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for row in samples.chunks(stride) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let idat = stored_zlib(&raw);
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    for (kind, data) in [(b"IHDR", header), (b"IDAT", idat), (b"IEND", Vec::new())] {
        bytes.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(&data);
        let mut checked = kind.to_vec();
        checked.extend_from_slice(&data);
        bytes.extend_from_slice(&png_crc(&checked).to_be_bytes());
    }
    bytes
}

/// A file named as a PNG whose bytes are not one: the format's signature and nothing a decoder can
/// read, so an edit that places it refuses rather than embedding bytes no reader can open.
#[must_use]
pub fn broken_png() -> Vec<u8> {
    let mut bytes = png();
    bytes.truncate(12);
    bytes
}

/// The same picture with one byte of its image chunk's checksum flipped: a damaged file the
/// pdf-lib's decoder embeds and a checksum-checking one refuses, which is why the writer
/// recomputes the checksums before it decodes.
#[must_use]
pub fn stale_crc_png() -> Vec<u8> {
    let mut bytes = png();
    if let Some((_, end)) = png_idat(&bytes)
        && let Some(crc) = bytes.get_mut(end)
    {
        *crc ^= 0xff;
    }
    bytes
}

/// The same picture whose image chunk declares only half its data: the chunk structure is whole, so
/// pdf-lib's decoder inflates what it can and embeds the partial samples, while a decoder that
/// validates the stream refuses. Only the writer refuses this one.
#[must_use]
pub fn short_data_png() -> Vec<u8> {
    let mut bytes = png();
    if let Some((start, end)) = png_idat(&bytes) {
        let kept = start + (end - start) / 2;
        let mut shorter = bytes[..kept].to_vec();
        shorter.extend_from_slice(&bytes[end..]);
        // The chunk's own length field, four bytes before its type.
        shorter[start - 8..start - 4].copy_from_slice(
            &u32::try_from(kept - start)
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        // The shortened chunk's own checksum, over its type and data.
        let crc = png_crc(&shorter[start - 4..kept]);
        shorter[kept..kept + 4].copy_from_slice(&crc.to_be_bytes());
        bytes = shorter;
    }
    bytes
}

/// The CRC-32 a PNG chunk carries, computed here so the fixture is built independently of the
/// writer that reads it: a shared bug would otherwise leave both sides agreeing on a wrong value.
fn png_crc(bytes: &[u8]) -> u32 {
    /// The polynomial CRC-32 is computed with.
    const POLYNOMIAL: u32 = 0xedb8_8320;
    /// The bits one byte holds.
    const BITS: u32 = 8;
    /// The one-byte-at-a-time table: a fifty-megabyte picture's chunk is checksummed byte by byte,
    /// and the bit-at-a-time loop would spend seconds on it in a debug build.
    static TABLE: std::sync::LazyLock<[u32; 256]> = std::sync::LazyLock::new(|| {
        let mut table = [0_u32; 256];
        for (index, entry) in table.iter_mut().enumerate() {
            let mut crc = u32::try_from(index).expect("a byte's own value");
            for _ in 0..BITS {
                crc = if crc & 1 == 0 {
                    crc >> 1
                } else {
                    POLYNOMIAL ^ (crc >> 1)
                };
            }
            *entry = crc;
        }
        table
    });
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc = TABLE[usize::try_from((crc ^ u32::from(byte)) & 0xff).expect("a byte")] ^ (crc >> 8);
    }
    !crc
}

/// A PNG's first image chunk: where its data starts and ends, past the signature and the chunk
/// header. Chunks are length(4) + type(4) + data(length) + crc(4).
fn png_idat(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut offset = 8;
    while let Some(header) = bytes.get(offset..offset + 12) {
        let length = usize::try_from(u32::from_be_bytes([
            header[0], header[1], header[2], header[3],
        ]))
        .unwrap_or(usize::MAX);
        if &header[4..8] == b"IDAT" {
            return Some((offset + 8, offset + 8 + length));
        }
        offset += 12 + length;
    }
    None
}

/// A valid small JPEG of the same picture, so a case can exercise the one embedded format the
/// reader passes through instead of re-encoding.
#[must_use]
pub fn jpeg() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .write_image(
            &picture_samples(),
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            image::ExtendedColorType::Rgb8,
        )
        .expect("a 4x2 RGB picture is a JPEG the encoder accepts");
    bytes
}

/// A minimal WebP: the RIFF container and one lossless chunk stating a 1x1 picture. Nothing decodes
/// it — a PDF refuses WebP before it embeds — so the header is the whole fixture.
#[must_use]
pub fn webp() -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    // Everything after the eight RIFF bytes: the form, one chunk header, its data and its pad.
    bytes.extend_from_slice(&18_u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8L");
    bytes.extend_from_slice(&5_u32.to_le_bytes());
    // The lossless signature, then 14 bits of width and 14 of height, each one less than its side.
    bytes.extend_from_slice(&[0x2f, 0, 0, 0, 0]);
    bytes.push(0);
    bytes
}

/// A real lossless WebP of the sample picture: a picture the engine's own writer can embed and the
/// page decodes.
#[must_use]
pub fn webp_picture() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .write_image(
            &picture_samples(),
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            image::ExtendedColorType::Rgb8,
        )
        .expect("a 4x2 RGB picture is a WebP the encoder accepts");
    bytes
}

/// A two-frame animated WebP whose frames carry the sample picture.
#[must_use]
pub fn animated_webp() -> Vec<u8> {
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(kind);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }
    let still = webp_picture();
    let mut offset = 12_usize;
    let frame_chunk = loop {
        let size =
            u32::from_le_bytes(still[offset + 4..offset + 8].try_into().expect("a chunk")) as usize;
        let end = offset + 8 + size + (size & 1);
        if matches!(&still[offset..offset + 4], b"VP8 " | b"VP8L") {
            break still[offset..end].to_vec();
        }
        offset = end;
    };
    let mut vp8x = vec![0x02, 0, 0, 0];
    let width = PICTURE_WIDTH - 1;
    let height = PICTURE_HEIGHT - 1;
    vp8x.extend_from_slice(&width.to_le_bytes()[..3]);
    vp8x.extend_from_slice(&height.to_le_bytes()[..3]);
    let mut anmf = Vec::new();
    anmf.extend_from_slice(&[0; 3]);
    anmf.extend_from_slice(&[0; 3]);
    anmf.extend_from_slice(&width.to_le_bytes()[..3]);
    anmf.extend_from_slice(&height.to_le_bytes()[..3]);
    anmf.extend_from_slice(&100_u32.to_le_bytes()[..3]);
    anmf.push(0);
    anmf.extend_from_slice(&frame_chunk);
    let mut body = Vec::new();
    body.extend_from_slice(b"WEBP");
    body.extend_from_slice(&chunk(b"VP8X", &vp8x));
    body.extend_from_slice(&chunk(b"ANIM", &[0; 6]));
    body.extend_from_slice(&chunk(b"ANMF", &anmf));
    body.extend_from_slice(&chunk(b"ANMF", &anmf));
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&body);
    bytes
}

/// A GIF of the sample picture.
#[must_use]
pub fn gif() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::gif::GifEncoder::new(&mut bytes)
        .write_image(
            &picture_samples(),
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            image::ExtendedColorType::Rgb8,
        )
        .expect("a 4x2 RGB picture is a GIF the encoder accepts");
    bytes
}

/// A two-frame animated GIF: one picture the reading names the rest of.
#[must_use]
pub fn animated_gif() -> Vec<u8> {
    let rgba = picture_rgba();
    let frame = || {
        image::Frame::new(
            image::RgbaImage::from_raw(PICTURE_WIDTH, PICTURE_HEIGHT, rgba.clone())
                .expect("the sample picture's pixels"),
        )
    };
    let mut bytes = Vec::new();
    image::codecs::gif::GifEncoder::new(&mut bytes)
        .encode_frames([frame(), frame()])
        .expect("a two-frame GIF the encoder accepts");
    bytes
}

/// A BMP of the sample picture.
#[must_use]
pub fn bmp() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::bmp::BmpEncoder::new(&mut bytes)
        .write_image(
            &picture_samples(),
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            image::ExtendedColorType::Rgb8,
        )
        .expect("a 4x2 RGB picture is a BMP the encoder accepts");
    bytes
}

/// A TIFF of the sample picture.
#[must_use]
pub fn tiff() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut cursor = Cursor::new(Vec::new());
    image::codecs::tiff::TiffEncoder::new(&mut cursor)
        .write_image(
            &picture_samples(),
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            image::ExtendedColorType::Rgb8,
        )
        .expect("a 4x2 RGB picture is a TIFF the encoder accepts");
    cursor.into_inner()
}

/// A one-entry ICO of the sample picture.
#[must_use]
pub fn ico() -> Vec<u8> {
    let rgba = picture_rgba();
    let frame = image::codecs::ico::IcoFrame::as_png(
        &rgba,
        PICTURE_WIDTH,
        PICTURE_HEIGHT,
        image::ExtendedColorType::Rgba8,
    )
    .expect("a 4x2 RGBA picture is an ICO frame");
    let mut bytes = Vec::new();
    image::codecs::ico::IcoEncoder::new(&mut bytes)
        .encode_images(&[frame])
        .expect("an ICO the encoder accepts");
    bytes
}

/// A two-page 1×1 greyscale TIFF.
#[must_use]
pub fn multi_page_tiff() -> Vec<u8> {
    fn ifd(pixel_offset: u32, next: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&9u16.to_le_bytes());
        let mut entry = |id: u16, kind: u16, count: u32, value: u32| {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        };
        entry(256, 4, 1, 1);
        entry(257, 4, 1, 1);
        entry(258, 3, 1, 8);
        entry(259, 3, 1, 1);
        entry(262, 3, 1, 1);
        entry(273, 4, 1, pixel_offset);
        entry(277, 3, 1, 1);
        entry(278, 4, 1, 1);
        entry(279, 4, 1, 1);
        out.extend_from_slice(&next.to_le_bytes());
        out
    }
    let mut bytes = b"II".to_vec();
    bytes.extend_from_slice(&42u16.to_le_bytes());
    bytes.extend_from_slice(&8u32.to_le_bytes());
    bytes.extend_from_slice(&ifd(122, 124));
    bytes.push(0);
    bytes.push(0);
    bytes.extend_from_slice(&ifd(238, 0));
    bytes.push(0);
    bytes
}

/// HEIC bytes: an `ftyp` box naming the HEIC brand.
#[must_use]
pub fn heic() -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, 0x18];
    bytes.extend_from_slice(b"ftypheic");
    bytes.extend_from_slice(&[0; 12]);
    bytes
}

/// A minimal SVG whose raster preview is the sample picture.
#[must_use]
pub fn svg() -> Vec<u8> {
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2" fill="red"/></svg>"#.to_vec()
}

/// An EMF whose one drawing record is a `STRETCHDIBITS` bitmap of the sample picture: a metafile
/// that carries its own raster.
#[must_use]
pub fn emf_with_bitmap() -> Vec<u8> {
    emf_bitmap_record(81)
}

/// An EMF whose one drawing record is a `SETDIBITSTODEVICE` bitmap of the sample picture.
#[must_use]
pub fn emf_setdibitstodevice() -> Vec<u8> {
    emf_bitmap_record(80)
}

fn emf_bitmap_record(record_type: u32) -> Vec<u8> {
    let samples = picture_samples();
    let row_bytes = usize::try_from(PICTURE_WIDTH * 3).expect("a small row");
    let mut dib = Vec::new();
    dib.extend_from_slice(&40_u32.to_le_bytes());
    dib.extend_from_slice(
        &i32::try_from(PICTURE_WIDTH)
            .expect("a small width")
            .to_le_bytes(),
    );
    dib.extend_from_slice(
        &i32::try_from(PICTURE_HEIGHT)
            .expect("a small height")
            .to_le_bytes(),
    );
    dib.extend_from_slice(&1_u16.to_le_bytes());
    dib.extend_from_slice(&24_u16.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());
    dib.extend_from_slice(&(PICTURE_WIDTH * PICTURE_HEIGHT * 3).to_le_bytes());
    dib.extend_from_slice(&[0_u8; 16]);
    let mut bits = Vec::new();
    for row in (0..PICTURE_HEIGHT as usize).rev() {
        bits.extend_from_slice(&samples[row * row_bytes..(row + 1) * row_bytes]);
    }
    let mut stretch = Vec::new();
    let size = 80 + dib.len() + bits.len();
    stretch.extend_from_slice(&record_type.to_le_bytes());
    stretch.extend_from_slice(&(size as u32).to_le_bytes());
    stretch.extend_from_slice(&[0_u8; 16]);
    for value in [0_i32, 0, 0, 0] {
        stretch.extend_from_slice(&value.to_le_bytes());
    }
    stretch.extend_from_slice(
        &i32::try_from(PICTURE_WIDTH)
            .expect("a small width")
            .to_le_bytes(),
    );
    stretch.extend_from_slice(
        &i32::try_from(PICTURE_HEIGHT)
            .expect("a small height")
            .to_le_bytes(),
    );
    stretch.extend_from_slice(&80_u32.to_le_bytes());
    stretch.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    stretch.extend_from_slice(&((80 + dib.len()) as u32).to_le_bytes());
    stretch.extend_from_slice(&(bits.len() as u32).to_le_bytes());
    stretch.extend_from_slice(&0_u32.to_le_bytes());
    stretch.extend_from_slice(&0x00CC_0020_u32.to_le_bytes());
    stretch.extend_from_slice(
        &i32::try_from(PICTURE_WIDTH)
            .expect("a small width")
            .to_le_bytes(),
    );
    stretch.extend_from_slice(
        &i32::try_from(PICTURE_HEIGHT)
            .expect("a small height")
            .to_le_bytes(),
    );
    assert_eq!(stretch.len(), 80);
    stretch.extend_from_slice(&dib);
    stretch.extend_from_slice(&bits);
    let mut emf = Vec::new();
    let total = 88 + 12 + stretch.len() + 20;
    emf.extend_from_slice(&1_u32.to_le_bytes());
    emf.extend_from_slice(&88_u32.to_le_bytes());
    for value in [0_i32, 0, 4, 2] {
        emf.extend_from_slice(&value.to_le_bytes());
    }
    for value in [0_i32, 0, 106, 53] {
        emf.extend_from_slice(&value.to_le_bytes());
    }
    emf.extend_from_slice(&0x464D_4520_u32.to_le_bytes());
    emf.extend_from_slice(&0x0001_0000_u32.to_le_bytes());
    emf.extend_from_slice(&(total as u32).to_le_bytes());
    emf.extend_from_slice(&4_u32.to_le_bytes());
    emf.extend_from_slice(&1_u16.to_le_bytes());
    emf.extend_from_slice(&0_u16.to_le_bytes());
    emf.extend_from_slice(&0_u32.to_le_bytes());
    emf.extend_from_slice(&0_u32.to_le_bytes());
    emf.extend_from_slice(&0_u32.to_le_bytes());
    emf.extend_from_slice(&1024_i32.to_le_bytes());
    emf.extend_from_slice(&768_i32.to_le_bytes());
    emf.extend_from_slice(&270_i32.to_le_bytes());
    emf.extend_from_slice(&203_i32.to_le_bytes());
    assert_eq!(emf.len(), 88);
    // EMR_SETMAPMODE: MM_TEXT, so the bitmap record's coordinates are device units.
    emf.extend_from_slice(&17_u32.to_le_bytes());
    emf.extend_from_slice(&12_u32.to_le_bytes());
    emf.extend_from_slice(&1_u32.to_le_bytes());
    emf.extend_from_slice(&stretch);
    emf.extend_from_slice(&14_u32.to_le_bytes());
    emf.extend_from_slice(&20_u32.to_le_bytes());
    emf.extend_from_slice(&[0_u8; 12]);
    emf
}

/// A placeable WMF whose one bitmap record is a `META_STRETCHDIB` of the sample picture.
#[must_use]
pub fn wmf_with_bitmap() -> Vec<u8> {
    let samples = picture_samples();
    let row_bytes = usize::try_from(PICTURE_WIDTH * 3).expect("a small row");
    let mut dib = Vec::new();
    dib.extend_from_slice(&40_u32.to_le_bytes());
    dib.extend_from_slice(
        &i32::try_from(PICTURE_WIDTH)
            .expect("a small width")
            .to_le_bytes(),
    );
    dib.extend_from_slice(
        &i32::try_from(PICTURE_HEIGHT)
            .expect("a small height")
            .to_le_bytes(),
    );
    dib.extend_from_slice(&1_u16.to_le_bytes());
    dib.extend_from_slice(&24_u16.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());
    dib.extend_from_slice(&(PICTURE_WIDTH * PICTURE_HEIGHT * 3).to_le_bytes());
    dib.extend_from_slice(&[0_u8; 16]);
    let mut bits = Vec::new();
    for row in (0..PICTURE_HEIGHT as usize).rev() {
        bits.extend_from_slice(&samples[row * row_bytes..(row + 1) * row_bytes]);
    }
    let mut tail = dib;
    tail.extend_from_slice(&bits);
    wmf_file(&wmf_stretchdib_record(&tail))
}

/// A placeable WMF whose `META_STRETCHDIB` record carries a PNG as its DIB.
#[must_use]
pub fn wmf_with_png_bitmap() -> Vec<u8> {
    wmf_file(&wmf_stretchdib_record(&png()))
}

/// A `META_STRETCHDIB` record holding `tail` after its fixed header.
fn wmf_stretchdib_record(tail: &[u8]) -> Vec<u8> {
    let mut record = Vec::new();
    let size = 28 + tail.len();
    record.extend_from_slice(&((size / 2) as u32).to_le_bytes());
    record.extend_from_slice(&0x0f43_u16.to_le_bytes());
    record.extend_from_slice(&0x00CC_0020_u32.to_le_bytes());
    for value in [0_u16, 2, 4, 0, 0, 2, 4, 0, 0] {
        record.extend_from_slice(&value.to_le_bytes());
    }
    assert_eq!(record.len(), 28);
    record.extend_from_slice(tail);
    record
}

/// A placeable WMF holding one record.
fn wmf_file(record: &[u8]) -> Vec<u8> {
    let mut wmf = Vec::new();
    wmf.extend_from_slice(&[0xd7, 0xcd, 0xc6, 0x9a]);
    wmf.extend_from_slice(&0_u16.to_le_bytes());
    for value in [0_i16, 0, 4, 2] {
        wmf.extend_from_slice(&value.to_le_bytes());
    }
    wmf.extend_from_slice(&1440_u16.to_le_bytes());
    wmf.extend_from_slice(&0_u32.to_le_bytes());
    wmf.extend_from_slice(&0_u16.to_le_bytes());
    assert_eq!(wmf.len(), 22);
    wmf.extend_from_slice(&1_u16.to_le_bytes());
    wmf.extend_from_slice(&9_u16.to_le_bytes());
    wmf.extend_from_slice(&0x0300_u16.to_le_bytes());
    wmf.extend_from_slice(&(((18 + record.len()) / 2) as u32).to_le_bytes());
    wmf.extend_from_slice(&0_u16.to_le_bytes());
    wmf.extend_from_slice(&((record.len() / 2) as u32).to_le_bytes());
    wmf.extend_from_slice(&0_u16.to_le_bytes());
    wmf.extend_from_slice(record);
    wmf
}

/// A bare OS/2 BITMAPCOREHEADER DIB of the sample picture.
#[must_use]
pub fn os2_dib() -> Vec<u8> {
    let samples = picture_samples();
    let row_bytes = usize::try_from(PICTURE_WIDTH * 3).expect("a small row");
    let mut dib = Vec::new();
    dib.extend_from_slice(&12_u32.to_le_bytes());
    dib.extend_from_slice(
        &u16::try_from(PICTURE_WIDTH)
            .expect("a small width")
            .to_le_bytes(),
    );
    dib.extend_from_slice(
        &u16::try_from(PICTURE_HEIGHT)
            .expect("a small height")
            .to_le_bytes(),
    );
    dib.extend_from_slice(&1_u16.to_le_bytes());
    dib.extend_from_slice(&24_u16.to_le_bytes());
    for row in (0..PICTURE_HEIGHT as usize).rev() {
        dib.extend_from_slice(&samples[row * row_bytes..(row + 1) * row_bytes]);
    }
    dib
}

// ── packages ────────────────────────────────────────────────────────────────────────────────────

/// A ZIP package from its parts, in the order given. Every part is DEFLATEd, the shape an OOXML
/// producer writes and the one a package reader opens.
fn package(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in parts {
        writer
            .start_file(*name, options)
            .expect("a part name is one a ZIP writer accepts");
        writer
            .write_all(bytes)
            .expect("a part's bytes fit the archive being built");
    }
    writer
        .finish()
        .expect("a ZIP writer closes the archive it built")
        .into_inner()
}

/// The XML declaration every part opens with, the one a producer writes.
const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

// ── docx ─────────────────────────────────────────────────────────────────────────────────────

/// The namespaces a Word part is written with: the body's own, the relationship one, and the four
/// a `w:drawing` names so a picture is written in the dialect a reader resolves.
const DOCX_NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#,
);

/// The four body paragraphs every Word builder carries, each a paragraph of its own so a `find`
/// matches one of them and a block edit has a distinct anchor per position. The first is styled
/// `Heading1`, so the paragraph style the styles part defines is one the body really uses; the
/// last carries the footnote reference, so the notes part is a note the body points at rather
/// than a definition nothing names.
const DOCX_PARAGRAPHS: &str = concat!(
    r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
    r#"<w:r><w:t xml:space="preserve">Alpha paragraph one</w:t></w:r></w:p>"#,
    r#"<w:p><w:r><w:rPr><w:rStyle w:val="Strong"/></w:rPr>"#,
    r#"<w:t xml:space="preserve">Beta paragraph two</w:t></w:r></w:p>"#,
    r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
    r#"<w:r><w:t xml:space="preserve">Gamma paragraph three</w:t></w:r></w:p>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Delta paragraph four</w:t></w:r>"#,
    r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr>"#,
    r#"<w:footnoteReference w:id="1"/></w:r></w:p>"#,
);

/// The body's section properties: the page a block is measured against, and the header and
/// footer references — the only route the reader reaches those two parts by.
const DOCX_SECTION: &str = concat!(
    r#"<w:sectPr><w:headerReference w:type="default" r:id="rId3"/>"#,
    r#"<w:footerReference w:type="default" r:id="rId4"/>"#,
    r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
    r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" "#,
    r#"w:header="709" w:footer="709" w:gutter="0"/></w:sectPr>"#,
);

/// A two-row, two-column table: a header row and one data row. Its cells are the plain paragraphs
/// the reader numbers (`R1: C1: …`) and the blocks a `find` inside a cell anchors on.
const DOCX_TABLE: &str = concat!(
    r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
    r#"<w:tblGrid><w:gridCol w:w="4675"/><w:gridCol w:w="4675"/></w:tblGrid>"#,
    r#"<w:tr><w:trPr><w:tblHeader/></w:trPr>"#,
    r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Header A</w:t></w:r></w:p></w:tc>"#,
    r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Header B</w:t></w:r></w:p></w:tc></w:tr>"#,
    r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Cell A</w:t></w:r></w:p></w:tc>"#,
    r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Cell B</w:t></w:r></w:p></w:tc></w:tr>"#,
    r#"</w:tbl>"#,
);

/// The paragraph a picture is placed in: an inline `w:drawing` naming `rId6` through `r:embed`.
/// The extent is the picture's own size at 96 dpi (1 px = 9525 EMU), so the reader shows it at the
/// size the file declares.
const DOCX_PICTURE_PARAGRAPH: &str = concat!(
    r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">"#,
    r#"<wp:extent cx="38100" cy="19050"/><wp:docPr id="1" name="Picture 1"/>"#,
    r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
    r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Picture 1"/><pic:cNvPicPr/></pic:nvPicPr>"#,
    r#"<pic:blipFill><a:blip r:embed="rId6"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
    r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="38100" cy="19050"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
    r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
);

/// A Word package around `body`, with the peripheral parts every Word builder carries. `image`,
/// when given, is embedded as `word/media/image1.png` and declared beside them.
fn docx_package(body: &str, image: Option<&[u8]>) -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document {DOCX_NAMESPACES}><w:body>{body}{DOCX_SECTION}</w:body></w:document>"
    );
    let mut rels = String::from(concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#,
        r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#,
    ));
    if image.is_some() {
        rels.push_str(
            r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
        );
    }
    rels.push_str("</Relationships>");
    let content_types = format!(
        concat!(
            "{}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
            "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
            "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
            "{}",
            "<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>",
            "<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>",
            "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>",
            "<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>",
            "<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>",
            "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>",
            "</Types>",
        ),
        DECLARATION,
        if image.is_some() {
            "<Default Extension=\"png\" ContentType=\"image/png\"/>"
        } else {
            ""
        },
    );
    let root_rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
        r#"</Relationships>"#,
    );
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", DOCX_STYLES.as_bytes()),
        ("word/numbering.xml", DOCX_NUMBERING.as_bytes()),
        ("word/header1.xml", DOCX_HEADER.as_bytes()),
        ("word/footer1.xml", DOCX_FOOTER.as_bytes()),
        ("word/footnotes.xml", DOCX_FOOTNOTES.as_bytes()),
    ];
    if let Some(image) = image {
        parts.push(("word/media/image1.png", image));
    }
    package(&parts)
}

/// The styles part: one paragraph style (`Heading1`, whose name is what the reader resolves the
/// heading level through), one character style, the note-reference character style, and the
/// document defaults a package needs to be one Word opens.
const DOCX_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr>"#,
    r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/>"#,
    r#"</w:rPr></w:rPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:styleId="Normal" w:default="1">"#,
    r#"<w:name w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1">"#,
    r#"<w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>"#,
    r#"<w:pPr><w:outlineLvl w:val="0"/></w:pPr>"#,
    r#"<w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="Strong">"#,
    r#"<w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="FootnoteReference">"#,
    r#"<w:name w:val="footnote reference"/>"#,
    r#"<w:rPr><w:vertAlign w:val="superscript"/></w:rPr></w:style>"#,
    r#"</w:styles>"#,
);

/// The numbering part: one abstract list and the `num` the body's `w:numId` names — the part a
/// `format_paragraph` with `list` grows rather than one it has to create.
const DOCX_NUMBERING: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:abstractNum w:abstractNumId="0">"#,
    r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/>"#,
    r#"<w:lvlText w:val="%1."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"</w:abstractNum>"#,
    r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
    r#"</w:numbering>"#,
);

/// The header part the body's section names.
const DOCX_HEADER: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Header text</w:t></w:r></w:p></w:hdr>"#,
);

/// The footer part the body's section names.
const DOCX_FOOTER: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Footer text</w:t></w:r></w:p></w:ftr>"#,
);

/// The footnotes part: the two separator entries Word always writes (which the reader skips,
/// because a separator is not text) and the one note the body references.
const DOCX_FOOTNOTES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#,
    r#"<w:footnote w:type="continuationSeparator" w:id="0">"#,
    r#"<w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#,
    r#"<w:footnote w:id="1"><w:p><w:r><w:t xml:space="preserve">Footnote one text</w:t></w:r></w:p></w:footnote>"#,
    r#"</w:footnotes>"#,
);

/// A valid `.docx` with the four body paragraphs, a heading and a character style, a list, a
/// header, a footer and one footnote — the input the whole Word edit vocabulary is exercised on.
#[must_use]
pub fn docx_basic() -> Vec<u8> {
    docx_package(DOCX_PARAGRAPHS, None)
}

/// [`docx_basic`]'s structure plus a two-row table after the paragraphs, so a case has a table to
/// address and a cell's text to find.
#[must_use]
pub fn docx_with_table() -> Vec<u8> {
    docx_package(&format!("{DOCX_PARAGRAPHS}{DOCX_TABLE}"), None)
}

/// A `.docx` whose body holds `{name}` and `{city}` as plain run text in one run: the sample
/// `docxtemplater` compiles. The peripheral parts are left out — a fill reads the body and writes
/// it back, and a part it never opens cannot be the reason a fill differs.
#[must_use]
pub fn docx_template() -> Vec<u8> {
    let document = format!(
        concat!(
            "{}<w:document {}><w:body>",
            "<w:p><w:r><w:t xml:space=\"preserve\">Hello {{name}} from {{city}}</w:t></w:r></w:p>",
            "<w:p><w:r><w:t xml:space=\"preserve\">{{name}}</w:t></w:r></w:p>",
            "</w:body></w:document>",
        ),
        DECLARATION, DOCX_NAMESPACES,
    );
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
        r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
        r#"</Types>"#,
    );
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
        r#"</Relationships>"#,
    );
    let document_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"</Relationships>"#,
    );
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="paragraph" w:styleId="Normal" w:default="1">"#,
        r#"<w:name w:val="Normal"/></w:style></w:styles>"#,
    );
    package(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", document_rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ])
}

/// [`docx_basic`] plus one embedded 4×2 PNG, placed in a paragraph of its own after the four:
/// the input the reader's picture arm and an `add_image` case both start from.
#[must_use]
pub fn docx_with_image() -> Vec<u8> {
    docx_package(
        &format!("{DOCX_PARAGRAPHS}{DOCX_PICTURE_PARAGRAPH}"),
        Some(&png()),
    )
}

// ── docx: the deeper reading surface ─────────────────────────────────────────────────────────

/// The namespace bindings a richer Word part needs beside the four a picture names: the
/// markup-compatibility pair a text box is written in, the shape namespace it draws through, and
/// the chart namespace a drawing names.
fn docx_rich_namespaces() -> String {
    format!(
        concat!(
            "{}",
            r#" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#,
            r#" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#,
            r#" xmlns:v="urn:schemas-microsoft-com:vml""#,
            r#" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart""#,
        ),
        DOCX_NAMESPACES,
    )
}

/// One Word relationship: the spelling every part of a package's own list uses.
fn docx_rel(id: &str, kind: &str, target: &str) -> String {
    let url = if kind.contains("://") {
        kind.to_owned()
    } else {
        format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}")
    };
    format!(r#"<Relationship Id="{id}" Type="{url}" Target="{target}"/>"#)
}

/// A Word document's relationship list from `entries`, in the order given.
fn docx_rels(entries: &[(&str, &str, &str)]) -> String {
    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, kind, target) in entries {
        rels.push_str(&docx_rel(id, kind, target));
    }
    rels.push_str("</Relationships>");
    rels
}

/// A Word package's `[Content_Types].xml`: the two package defaults, `defaults` beside them, the
/// body's own override and `overrides` after it.
fn docx_content_types(defaults: &[(&str, &str)], overrides: &[(&str, &str)]) -> String {
    docx_content_types_of(DOCX_MAIN_TYPE, defaults, overrides)
}

/// The content type of a Word part this corpus adds: the styles, header, footer and notes parts
/// share the document's namespace, and a chart or a comment part its own.
const DOCX_STYLES_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
const DOCX_HEADER_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const DOCX_FOOTER_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const DOCX_FOOTNOTES_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";
const DOCX_ENDNOTES_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml";
const DOCX_COMMENTS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const DOCX_NUMBERING_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const DOCX_CHART_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

/// A Word package around `body`, written with `namespaces`, whose document relationships are
/// `rels`, whose `[Content_Types].xml` is `content_types`, and which holds `parts` beside the
/// body. Every part is declared and every relationship points at a part that exists.
fn docx_package_around(
    body: &str,
    namespaces: &str,
    rels: &str,
    content_types: &str,
    parts: &[(&str, &[u8])],
) -> Vec<u8> {
    let document =
        format!("{DECLARATION}<w:document {namespaces}><w:body>{body}</w:body></w:document>");
    docx_package_of(&document, rels, content_types, parts)
}

/// A Word package around the exact `word/document.xml` bytes, for the documents whose own markup is
/// not a body this builder can wrap — including one whose bytes are not valid UTF-8.
fn docx_package_of(
    document: impl AsRef<[u8]>,
    rels: &str,
    content_types: &str,
    parts: &[(&str, &[u8])],
) -> Vec<u8> {
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
        r#"</Relationships>"#,
    );
    let mut owned: Vec<(String, Vec<u8>)> = vec![
        (
            "[Content_Types].xml".to_owned(),
            content_types.as_bytes().to_vec(),
        ),
        ("_rels/.rels".to_owned(), root_rels.as_bytes().to_vec()),
        ("word/document.xml".to_owned(), document.as_ref().to_vec()),
        (
            "word/_rels/document.xml.rels".to_owned(),
            rels.as_bytes().to_vec(),
        ),
    ];
    for (name, bytes) in parts {
        owned.push(((*name).to_owned(), bytes.to_vec()));
    }
    let entries: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    package(&entries)
}

/// A Word document whose body carries every kind of tracked change and whose comments part holds
/// a thread: an insertion, a deletion, a move, a formatting change on a run, on a paragraph and on
/// a section, the four paragraph-mark revisions, a comment that starts and ends a range, a
/// referenced comment and one nothing names.
#[must_use]
pub fn docx_tracked_and_commented() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:pPrChange w:author="Anna Petrova"/></w:pPr>"#,
        r#"<w:commentRangeStart w:id="1"/>"#,
        r#"<w:r><w:rPr><w:rPrChange w:author="Ivan Petrov"/></w:rPr><w:t>Kept sentence</w:t></w:r>"#,
        r#"<w:ins w:author="Ivan Petrov"><w:r><w:t xml:space="preserve"> added words</w:t></w:r></w:ins>"#,
        r#"<w:del w:author="Anna Petrova"><w:r><w:delText xml:space="preserve"> removed words</w:delText></w:r></w:del>"#,
        r#"<w:commentRangeEnd w:id="1"/>"#,
        r#"<w:r><w:commentReference w:id="1"/></w:r>"#,
        r#"<w:moveFrom w:author="Anna Petrova"><w:r><w:t xml:space="preserve"> moved away</w:t></w:r></w:moveFrom>"#,
        r#"<w:moveTo w:author="Anna Petrova"><w:r><w:t xml:space="preserve"> moved here</w:t></w:r></w:moveTo>"#,
        r#"<w:r><w:commentReference w:id="2"/></w:r>"#,
        r#"<w:r><w:footnoteReference w:id="9"/></w:r>"#,
        r#"<w:ins w:author="Ivan Petrov"/></w:p>"#,
        r#"<w:p><w:pPr><w:rPr><w:ins w:author="Anna Petrova"/><w:del w:author="Ivan Petrov"/>"#,
        r#"<w:moveTo w:author="Anna Petrova"/><w:moveFrom w:author="Ivan Petrov"/></w:rPr></w:pPr>"#,
        r#"<w:r><w:t>Paragraph mark revisions</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:sectPrChange w:author="Anna Petrova"/></w:sectPr>"#,
    );
    let comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:comment w:id="1" w:author="Anna Petrova"><w:p><w:r><w:t>Needs a citation</w:t></w:r></w:p></w:comment>"#,
        r#"<w:comment w:id="2" w:author="Ivan Petrov"><w:p><w:r><w:t>Agreed, I will add one</w:t></w:r></w:p></w:comment>"#,
        r#"<w:comment w:id="3" w:author="Maria"><w:p><w:r><w:t>Third opinion</w:t></w:r></w:p></w:comment>"#,
        r#"</w:comments>"#,
    );
    let rels = docx_rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId2", "comments", "comments.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/comments.xml", DOCX_COMMENTS_TYPE),
        ],
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/comments.xml", comments.as_bytes()),
        ],
    )
}

/// A Word document whose one story holds a heading, a field instruction, an external hyperlink, an
/// internal one, and a text box written twice (as the `mc:Choice` and the `mc:Fallback` beside it),
/// under a section with a default header, a first-page header and a footer.
#[must_use]
pub fn docx_text_box_and_links() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Overview</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:fldSimple w:instr=" PAGE \* MERGEFORMAT "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:r></w:p>"#,
        r#"<w:p><w:r><w:fldSimple w:instr=""><w:r><w:t>?</w:t></w:r></w:fldSimple></w:r></w:p>"#,
        r#"<w:p><w:hyperlink r:id="rId6"><w:r><w:t>external site</w:t></w:r></w:hyperlink></w:p>"#,
        r#"<w:p><w:hyperlink w:anchor="top"><w:r><w:t>internal jump</w:t></w:r></w:hyperlink></w:p>"#,
        r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
        r#"<w:p><w:r><w:t>Boxed text</w:t></w:r></w:p>"#,
        r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
        r#"<mc:Fallback><w:pict><v:shape><v:textbox><w:txbxContent>"#,
        r#"<w:p><w:r><w:t>Boxed text</w:t></w:r></w:p>"#,
        r#"</w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId3"/>"#,
        r#"<w:headerReference w:type="first" r:id="rId7"/>"#,
        r#"<w:footerReference w:type="default" r:id="rId4"/>"#,
        r#"<w:footerReference w:type="even" r:id="rId8"/></w:sectPr>"#,
    );
    let rels = docx_rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId3", "header", "header1.xml"),
        ("rId4", "footer", "footer1.xml"),
        ("rId6", "hyperlink", "https://example.com/report"),
        ("rId7", "header", "header2.xml"),
        ("rId8", "footer", "footer2.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/header1.xml", DOCX_HEADER_TYPE),
            ("/word/header2.xml", DOCX_HEADER_TYPE),
            ("/word/footer1.xml", DOCX_FOOTER_TYPE),
            ("/word/footer2.xml", DOCX_FOOTER_TYPE),
        ],
    );
    let namespaces = docx_rich_namespaces();
    docx_package_around(
        body,
        &namespaces,
        &rels,
        &types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/header1.xml", DOCX_HEADER.as_bytes()),
            (
                "word/header2.xml",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
                    r#"<w:p><w:r><w:t>First page header</w:t></w:r></w:p></w:hdr>"#,
                )
                .as_bytes(),
            ),
            ("word/footer1.xml", DOCX_FOOTER.as_bytes()),
            (
                "word/footer2.xml",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
                    r#"<w:p><w:r><w:t>Even page footer</w:t></w:r></w:p></w:ftr>"#,
                )
                .as_bytes(),
            ),
        ],
    )
}

/// The chart namespace a Word body that draws a chart declares: the `c:chart` reference is that
/// namespace's, and a part that never binds `c` names no chart.
const DOCX_CHART_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

/// The namespaces of a Word body that draws charts: [`DOCX_NAMESPACES`] and the chart one.
fn docx_chart_namespaces() -> String {
    format!("{DOCX_NAMESPACES} xmlns:c=\"{DOCX_CHART_NS}\"")
}

/// The paragraph a chart is drawn in: an inline `w:drawing` naming `id` through `r:id`.
fn docx_chart_paragraph(id: &str) -> String {
    format!(
        concat!(
            r#"<w:p><w:drawing><wp:inline><a:graphic><a:graphicData>"#,
            r#"<c:chart r:id="{}"/>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:p>"#,
        ),
        id,
    )
}

/// The chart space header and footer every chart part this corpus writes shares.
const CHART_OPEN: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart>"#;
const CHART_CLOSE: &str = "</c:chart></c:chartSpace>";

/// A rich-text run of a chart title, axis title or data label.
fn chart_rich(text: &str) -> String {
    format!(r#"<c:tx><c:rich><a:p><a:r><a:t>{text}</a:t></a:r></a:p></c:rich></c:tx>"#)
}

/// One chart series: its `name`, the `categories` and the `values` it caches, and `extra` inside
/// the series element.
fn chart_series(name: &str, categories: &[&str], values: &[&str], extra: &str) -> String {
    let mut cats = String::new();
    for (index, category) in categories.iter().enumerate() {
        cats.push_str(&format!(
            r#"<c:pt idx="{index}"><c:v>{category}</c:v></c:pt>"#
        ));
    }
    let mut vals = String::new();
    for (index, value) in values.iter().enumerate() {
        vals.push_str(&format!(r#"<c:pt idx="{index}"><c:v>{value}</c:v></c:pt>"#));
    }
    format!(
        concat!(
            "<c:ser>",
            r#"<c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:pt idx="0"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>"#,
            "{}",
            "<c:cat><c:strCache>{}</c:strCache></c:cat>",
            "<c:val><c:numCache>{}</c:numCache></c:val>",
            "</c:ser>",
        ),
        name, extra, cats, vals,
    )
}

/// A chart part: a column chart with a title, an axis title, a data label, two named series and a
/// second series carrying three values past the reading's bound.
#[must_use]
pub fn docx_chart_part() -> Vec<u8> {
    let first = chart_series(
        "Revenue",
        &["Jan", "Feb"],
        &["10", "20"],
        &format!(r#"<c:dLbl>{}</c:dLbl>"#, chart_rich("Q1 total")),
    );
    let many: Vec<String> = (0..28).map(|index| index.to_string()).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let second = chart_series("Cost", &["Jan", "Feb"], &many, "");
    let axis = format!(
        r#"<c:catAx><c:title>{}</c:title></c:catAx>"#,
        chart_rich("Month")
    );
    let part = format!(
        concat!(
            "{}",
            r#"<c:title>{}</c:title>"#,
            "<c:plotArea>{}<c:barChart><c:barDir val=\"col\"/>{}{}</c:barChart></c:plotArea>",
            "{}",
        ),
        CHART_OPEN,
        chart_rich("Quarterly sales"),
        axis,
        first,
        second,
        CHART_CLOSE,
    );
    part.into_bytes()
}

/// A Word document drawing the column chart of [`docx_chart_part`] between two paragraphs.
#[must_use]
pub fn docx_with_chart() -> Vec<u8> {
    let body = format!(
        "{}{}{}",
        r#"<w:p><w:r><w:t>Before the chart</w:t></w:r></w:p>"#,
        docx_chart_paragraph("rId6"),
        r#"<w:p><w:r><w:t>After the chart</w:t></w:r></w:p>"#,
    );
    let rels = docx_rels(&[("rId6", "chart", "charts/chart1.xml")]);
    let types = docx_content_types(&[], &[("/word/charts/chart1.xml", DOCX_CHART_TYPE)]);
    let chart = docx_chart_part();
    docx_package_around(
        &body,
        &docx_chart_namespaces(),
        &rels,
        &types,
        &[("word/charts/chart1.xml", &chart)],
    )
}

/// A Word document whose five chart parts are the ones a reading cannot describe: a part that is
/// no chart, an extended `chartEx` part, a part whose values live only in a workbook, a part whose
/// values sit in the attached table, and a bubble chart whose points carry sizes.
#[must_use]
pub fn docx_with_unreadable_charts() -> Vec<u8> {
    let bubble_plot = format!(
        r#"<c:plotArea><c:bubbleChart>{}</c:bubbleChart></c:plotArea>"#,
        concat!(
            "<c:ser>",
            r#"<c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Reach</c:v></c:pt></c:strCache></c:strRef></c:tx>"#,
            r#"<c:cat><c:strCache><c:pt idx="0"><c:v>North</c:v></c:pt></c:strCache></c:cat>"#,
            r#"<c:val><c:numCache><c:pt idx="0"><c:v>10</c:v></c:pt></c:numCache></c:val>"#,
            r#"<c:bubbleSize><c:numCache><c:pt idx="0"><c:v>12</c:v></c:pt></c:numCache></c:bubbleSize>"#,
            "</c:ser>",
        ),
    );
    let bubble = format!("{CHART_OPEN}{bubble_plot}{CHART_CLOSE}");
    let uncached = format!(
        "{}{}{}",
        CHART_OPEN,
        concat!(
            r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:ser>"#,
            r#"<c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val>"#,
            r#"</c:ser></c:barChart></c:plotArea>"#,
        ),
        CHART_CLOSE,
    );
    let attached = uncached.replace("<c:chart>", r#"<c:externalData r:id="rId9"/><c:chart>"#);
    let extended = r#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData/></cx:chartSpace>"#;
    let body = (1..=5).fold(String::new(), |body, index| {
        format!("{body}{}", docx_chart_paragraph(&format!("rId{index}")))
    });
    let rels = docx_rels(&[
        ("rId1", "chart", "charts/chart1.xml"),
        ("rId2", "chart", "charts/chart2.xml"),
        ("rId3", "chart", "charts/chart3.xml"),
        ("rId4", "chart", "charts/chart4.xml"),
        ("rId5", "chart", "charts/chart5.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/charts/chart1.xml", DOCX_CHART_TYPE),
            ("/word/charts/chart2.xml", DOCX_CHART_TYPE),
            ("/word/charts/chart3.xml", DOCX_CHART_TYPE),
            ("/word/charts/chart4.xml", DOCX_CHART_TYPE),
            ("/word/charts/chart5.xml", DOCX_CHART_TYPE),
        ],
    );
    docx_package_around(
        &body,
        &docx_chart_namespaces(),
        &rels,
        &types,
        &[
            ("word/charts/chart1.xml", b"<chart/>"),
            ("word/charts/chart2.xml", extended.as_bytes()),
            ("word/charts/chart3.xml", uncached.as_bytes()),
            ("word/charts/chart4.xml", attached.as_bytes()),
            ("word/charts/chart5.xml", bubble.as_bytes()),
        ],
    )
}

/// A Word document whose chart parts name every kind a chart reading recognizes, one part with no
/// kind at all, and one part carrying more series, axis titles and a category-only series than the
/// reading prints.
#[must_use]
pub fn docx_with_every_chart_kind() -> Vec<u8> {
    let kinds = format!(
        "{}{}{}",
        CHART_OPEN,
        concat!(
            "<c:plotArea>",
            "<c:areaChart/><c:area3DChart/>",
            r#"<c:barChart><c:barDir val="bar"/></c:barChart>"#,
            r#"<c:bar3DChart><c:barDir val="bar"/></c:bar3DChart>"#,
            r#"<c:bar3DChart><c:barDir val="col"/></c:bar3DChart>"#,
            "<c:bubbleChart/><c:doughnutChart/>",
            "<c:lineChart/><c:line3DChart/>",
            r#"<c:ofPieChart><c:ofPieType val="bar"/></c:ofPieChart>"#,
            "<c:ofPieChart/>",
            "<c:pieChart/><c:pie3DChart/><c:radarChart/><c:scatterChart/><c:stockChart/>",
            "<c:surfaceChart/><c:surface3DChart/>",
            r#"<c:barChart><c:grouping val="stacked"/></c:barChart>"#,
            r#"<c:barChart><c:grouping val="percentStacked"/></c:barChart>"#,
            "</c:plotArea>",
        ),
        CHART_CLOSE,
    );
    let no_kind = format!("{CHART_OPEN}<c:plotArea/>{CHART_CLOSE}");
    let mut many_series = String::from("<c:plotArea>");
    for index in 0..7 {
        many_series.push_str(&format!(
            r#"<c:catAx><c:title>{}</c:title></c:catAx>"#,
            chart_rich(&format!("Axis {index}")),
        ));
    }
    many_series.push_str(r#"<c:barChart><c:barDir val="col"/>"#);
    many_series.push_str(concat!(
        "<c:ser>",
        r#"<c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Named but empty</c:v></c:pt></c:strCache></c:strRef></c:tx>"#,
        r#"<c:cat><c:strCache><c:pt idx="0"><c:v>North</c:v></c:pt><c:pt idx="1"><c:v>South</c:v></c:pt></c:strCache></c:cat>"#,
        r#"<c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val>"#,
        "</c:ser>",
    ));
    for index in 0..9 {
        many_series.push_str(&chart_series(
            &format!("Series {index}"),
            &["Q1"],
            &["1"],
            "",
        ));
    }
    many_series.push_str("</c:barChart></c:plotArea>");
    let bounded = format!("{CHART_OPEN}{many_series}{CHART_CLOSE}");

    let body = (1..=3).fold(String::new(), |body, index| {
        format!("{body}{}", docx_chart_paragraph(&format!("rId{index}")))
    });
    let rels = docx_rels(&[
        ("rId1", "chart", "charts/chart1.xml"),
        ("rId2", "chart", "charts/chart2.xml"),
        ("rId3", "chart", "charts/chart3.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/charts/chart1.xml", DOCX_CHART_TYPE),
            ("/word/charts/chart2.xml", DOCX_CHART_TYPE),
            ("/word/charts/chart3.xml", DOCX_CHART_TYPE),
        ],
    );
    docx_package_around(
        &body,
        &docx_chart_namespaces(),
        &rels,
        &types,
        &[
            ("word/charts/chart1.xml", kinds.as_bytes()),
            ("word/charts/chart2.xml", no_kind.as_bytes()),
            ("word/charts/chart3.xml", bounded.as_bytes()),
        ],
    )
}

/// A Word document whose one tracked change names no author: the summary line without an author
/// list.
#[must_use]
pub fn docx_anonymous_revision() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Plain </w:t></w:r>"#,
        r#"<w:ins><w:r><w:t>anonymous addition</w:t></w:r></w:ins></w:p>"#,
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word document with a table whose first row spans two columns, whose second row is an
/// insertion, whose first cell of the third row is a deletion, whose last cell continues the
/// vertical merge above it, and whose own properties are revised.
#[must_use]
pub fn docx_with_rich_table() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t>Before the table</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblPrChange w:author="Anna"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:p><w:r><w:t>X</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:trPr><w:ins w:author="Ivan"/></w:trPr>"#,
        r#"<w:tc><w:p><w:r><w:t>Inserted row</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:p><w:r><w:t>Second</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:p><w:r><w:t>Third</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:cellDel/><w:cellMerge/></w:tcPr><w:p><w:r><w:t>Gone</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Origin</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:p><w:r><w:t>Y</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcPrChange w:author="Anna"/></w:tcPr><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word document whose footnotes and endnotes parts each define one note that nothing in the
/// body references.
#[must_use]
pub fn docx_with_unreferenced_notes() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t>Body without a note reference</w:t></w:r>"#,
        r#"<w:r><w:endnoteReference w:id="9"/></w:r></w:p>"#,
    );
    let footnotes = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#,
        r#"<w:footnote w:id="1"><w:p><w:r><w:t>Unreferenced footnote</w:t></w:r></w:p></w:footnote>"#,
        r#"</w:footnotes>"#,
    );
    let endnotes = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:endnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:endnote>"#,
        r#"<w:endnote w:id="1"><w:p><w:r><w:t>Unreferenced endnote</w:t></w:r></w:p></w:endnote>"#,
        r#"</w:endnotes>"#,
    );
    let rels = docx_rels(&[
        ("rId5", "footnotes", "footnotes.xml"),
        ("rId6", "endnotes", "endnotes.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/footnotes.xml", DOCX_FOOTNOTES_TYPE),
            ("/word/endnotes.xml", DOCX_ENDNOTES_TYPE),
        ],
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/endnotes.xml", endnotes.as_bytes()),
        ],
    )
}

const DOCX_COMMENTS_EXTENDED_TYPE: &str = "application/vnd.ms-word.commentsExtended+xml";

/// The page a directly built Word fixture states: US Letter with one-inch margins, so the engine
/// and the reference lay the same column out.
const DOCX_FIXTURE_SECTION: &str = concat!(
    r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/>"#,
    r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" "#,
    r#"w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#,
);

/// A Word document carrying every unaccepted change the renderer draws: an insertion, a deletion,
/// a move in both its halves, a formatting-only change, a block-level inserted paragraph and table,
/// a block-level deleted paragraph, and a paragraph-mark, table, row and cell revision it names as
/// not drawn. A second page carries a change of its own.
#[must_use]
pub fn docx_tracked_render() -> Vec<u8> {
    let body = format!(
        "{}{}",
        concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">The committee </w:t></w:r>"#,
            r#"<w:ins w:author="Anna Petrova"><w:r><w:t xml:space="preserve">approved </w:t></w:r></w:ins>"#,
            r#"<w:del w:author="Ivan Petrov"><w:r><w:delText xml:space="preserve">rejected </w:delText></w:r></w:del>"#,
            r#"<w:r><w:t>the proposal.</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:rPr><w:rPrChange w:author="Anna Petrova"><w:rPr><w:b/></w:rPr></w:rPrChange></w:rPr>"#,
            r#"<w:t xml:space="preserve">A formatting-only change </w:t></w:r>"#,
            r#"<w:r><w:t>in this paragraph.</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">The plan </w:t></w:r>"#,
            r#"<w:moveFrom w:author="Maria"><w:r><w:t xml:space="preserve">was drafted </w:t></w:r></w:moveFrom>"#,
            r#"<w:moveTo w:author="Maria"><w:r><w:t xml:space="preserve">is final </w:t></w:r></w:moveTo>"#,
            r#"<w:r><w:t>now.</w:t></w:r></w:p>"#,
            r#"<w:ins w:author="Anna Petrova"><w:p><w:r><w:t>An inserted paragraph stands on its own.</w:t></w:r></w:p></w:ins>"#,
            r#"<w:ins w:author="Anna Petrova"><w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4675"/><w:gridCol w:w="4675"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Inserted cell A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Inserted cell B</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:ins>"#,
            r#"<w:del w:author="Ivan Petrov"><w:p><w:r><w:t>A deleted paragraph stays visible to a reviewer.</w:t></w:r></w:p></w:del>"#,
            r#"<w:p><w:pPr><w:rPr><w:ins w:author="Anna Petrova"/></w:rPr></w:pPr>"#,
            r#"<w:r><w:t>Paragraph mark revision.</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblPrChange w:author="Maria"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4675"/><w:gridCol w:w="4675"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:ins w:author="Ivan Petrov"/><w:trPrChange w:author="Maria"/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/><w:cellIns w:author="Ivan Petrov"/><w:tcPrChange w:author="Maria"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Revised row cell</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Plain cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
            r#"<w:p><w:ins w:author="Maria"><w:r><w:t>A second page carries its own insertion.</w:t></w:r></w:ins></w:p>"#,
        ),
        DOCX_FIXTURE_SECTION
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId1", "styles", "styles.xml")]),
        &docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]),
        &[("word/styles.xml", DOCX_STYLES.as_bytes())],
    )
}

/// A Word document whose page carries several footnotes with non-sequential ids, a stated lower-roman
/// format restarting each section, and one note long enough to continue on the next page. Both the
/// separator and the continuation separator are stated.
#[must_use]
pub fn docx_footnote_heavy() -> Vec<u8> {
    let long =
        "This note keeps running down the page and goes on overleaf with its own rule. ".repeat(80);
    let mut filler = String::new();
    for n in 1..=45 {
        filler.push_str(&format!(
            r#"<w:p><w:r><w:t>Body line {n} stands above the note area and moves when the notes need room.</w:t></w:r></w:p>"#
        ));
    }
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">The first paragraph names two notes</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="3"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> and</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="9"/></w:r>"#,
            r#"<w:r><w:t>.</w:t></w:r></w:p>"#,
            "{filler}",
            r#"<w:p><w:pPr><w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/>"#,
            r#"<w:numRestart w:val="eachSect"/></w:footnotePr>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
            r#"</w:sectPr></w:pPr><w:r><w:t>End of the first section.</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">The second section restarts its numbering</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="12"/></w:r>"#,
            r#"<w:r><w:t>.</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:footnotePr><w:numFmt w:val="lowerRoman"/>"#,
            r#"<w:numRestart w:val="eachSect"/></w:footnotePr>"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
            r#"</w:sectPr>"#,
        ),
        filler = filler,
    );
    let footnotes = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="3"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> The first note.</w:t></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="9"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> {long}</w:t></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="12"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> The second section's note.</w:t></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="20"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> An unreferenced note.</w:t></w:r></w:p></w:footnote>"#,
            r#"</w:footnotes>"#,
        ),
        long = long
    );
    let settings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:footnotePr><w:numFmt w:val="lowerRoman"/><w:numRestart w:val="eachSect"/></w:footnotePr>"#,
        r#"</w:settings>"#,
    );
    let rels = docx_rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId5", "footnotes", "footnotes.xml"),
        ("rId7", "settings", "settings.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/footnotes.xml", DOCX_FOOTNOTES_TYPE),
            (
                "/word/settings.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml",
            ),
        ],
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
        ],
    )
}

/// A Word document whose body references two endnotes with non-sequential ids and whose endnotes part
/// defines a third nothing references. The document states no numbering format, so endnotes are
/// lower roman. Both separators are stated.
#[must_use]
pub fn docx_endnote_story() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">The report cites its first source</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteReference w:id="2"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> and its second</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteReference w:id="5"/></w:r>"#,
        r#"<w:r><w:t>.</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Body text stands before the endnote story begins.</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
        r#"</w:sectPr>"#,
    );
    let endnotes = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:endnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:endnote>"#,
        r#"<w:endnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:endnote>"#,
        r#"<w:endnote w:id="2"><w:p><w:r><w:endnoteRef/></w:r><w:r><w:t xml:space="preserve"> The first source.</w:t></w:r></w:p></w:endnote>"#,
        r#"<w:endnote w:id="5"><w:p><w:r><w:endnoteRef/></w:r><w:r><w:t xml:space="preserve"> The second source.</w:t></w:r></w:p></w:endnote>"#,
        r#"<w:endnote w:id="7"><w:p><w:r><w:t>An endnote nothing references.</w:t></w:r></w:p></w:endnote>"#,
        r#"</w:endnotes>"#,
    );
    let rels = docx_rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId6", "endnotes", "endnotes.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/endnotes.xml", DOCX_ENDNOTES_TYPE),
        ],
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/endnotes.xml", endnotes.as_bytes()),
        ],
    )
}

/// A Word document carrying a hidden run beside visible text, and a run that states its hidden flag
/// off.
#[must_use]
pub fn docx_hidden_run() -> Vec<u8> {
    let body = format!(
        "{}{}",
        concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">Visible start </w:t></w:r>"#,
            r#"<w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden middle</w:t></w:r>"#,
            r#"<w:r><w:t xml:space="preserve"> visible end.</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rStyle w:val="HiddenChar"/></w:rPr><w:t xml:space="preserve"> style hidden</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:vanish w:val="0"/></w:rPr><w:t xml:space="preserve"> Shown again.</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="HiddenPara"/></w:pPr><w:r><w:t>hidden paragraph text</w:t></w:r></w:p>"#,
        ),
        DOCX_FIXTURE_SECTION
    );
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="character" w:styleId="HiddenChar"><w:rPr><w:vanish/></w:rPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="HiddenPara"><w:rPr><w:vanish/></w:rPr></w:style>"#,
        r#"</w:styles>"#,
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId1", "styles", "styles.xml")]),
        &docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]),
        &[("word/styles.xml", styles.as_bytes())],
    )
}

/// A Word document whose conditional table-style regions meet geometry the reading and the page
/// must resolve alike: skipped grid columns, an empty row, an empty cell and overlapping merges.
#[must_use]
pub fn docx_conditional_hidden_geometry() -> Vec<u8> {
    let cell = |text: &str| format!(r#"<w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#);
    let body = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="FirstCol"/><w:tblLook w:firstColumn="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr>{grid_before}</w:tr>"#,
            r#"<w:tr>{hidden}{visible}</w:tr></w:tbl>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="FirstRow"/><w:tblLook w:firstRow="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid>"#,
            r#"<w:tr/><w:tr>{empty_row}</w:tr></w:tbl>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="FirstCol"/><w:tblLook w:firstColumn="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc/>{empty_cell_hidden}{empty_cell_visible}</w:tr></w:tbl>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="FirstCol"/><w:tblLook w:firstColumn="1"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/><w:gridSpan w:val="2"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>T4ORIGIN</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>T4CONTINUEFIRST</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>T4CONTINUESECOND</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            "{section}",
        ),
        grid_before = cell("T1GRIDBEFORE"),
        hidden = cell("T1HIDDEN"),
        visible = cell("T1VISIBLE"),
        empty_row = cell("T2EMPTYROW"),
        empty_cell_hidden = cell("T3EMPTYCELLHIDDEN"),
        empty_cell_visible = cell("T3EMPTYCELLVISIBLE"),
        section = DOCX_FIXTURE_SECTION,
    );
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:docDefaults><w:rPrDefault><w:rPr>"#,
        r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/>"#,
        r#"</w:rPr></w:rPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="table" w:styleId="FirstRow">"#,
        r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:vanish/></w:rPr></w:tblStylePr></w:style>"#,
        r#"<w:style w:type="table" w:styleId="FirstCol">"#,
        r#"<w:tblStylePr w:type="firstCol"><w:rPr><w:vanish/></w:rPr></w:tblStylePr></w:style>"#,
        r#"</w:styles>"#,
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId1", "styles", "styles.xml")]),
        &docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]),
        &[("word/styles.xml", styles.as_bytes())],
    )
}

/// A Word document carrying a comment thread: a comment anchored to the body, a reply that answers
/// it, and a comment nothing anchors.
#[must_use]
pub fn docx_comment_thread() -> Vec<u8> {
    let body = format!(
        "{}{}",
        concat!(
            r#"<w:p><w:commentRangeStart w:id="1"/>"#,
            r#"<w:r><w:t xml:space="preserve">The sentence under review </w:t></w:r>"#,
            r#"<w:commentRangeEnd w:id="1"/>"#,
            r#"<w:r><w:commentReference w:id="1"/></w:r>"#,
            r#"<w:r><w:t>stands on the first page.</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Ordinary body text follows.</w:t></w:r></w:p>"#,
        ),
        DOCX_FIXTURE_SECTION
    );
    let comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">"#,
        r#"<w:comment w:id="1" w:author="Anna Petrova"><w:p w14:paraId="11111111"><w:r><w:t>Needs a citation</w:t></w:r></w:p></w:comment>"#,
        r#"<w:comment w:id="2" w:author="Ivan Petrov"><w:p w14:paraId="22222222"><w:r><w:t>Agreed, I will add one</w:t></w:r></w:p></w:comment>"#,
        r#"<w:comment w:id="3" w:author="Maria"><w:p w14:paraId="33333333"><w:r><w:t>Unanchored note</w:t></w:r></w:p></w:comment>"#,
        r#"</w:comments>"#,
    );
    let extended = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">"#,
        r#"<w15:commentEx w15:paraId="11111111" w15:done="0"/>"#,
        r#"<w15:commentEx w15:paraId="22222222" w15:paraIdParent="11111111" w15:done="0"/>"#,
        r#"<w15:commentEx w15:paraId="33333333" w15:done="0"/>"#,
        r#"</w15:commentsEx>"#,
    );
    let rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#,
        r#"</Relationships>"#,
    )
    .to_string();
    let types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/comments.xml", DOCX_COMMENTS_TYPE),
            ("/word/commentsExtended.xml", DOCX_COMMENTS_EXTENDED_TYPE),
        ],
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/comments.xml", comments.as_bytes()),
            ("word/commentsExtended.xml", extended.as_bytes()),
        ],
    )
}

/// A Word document whose media and embedded parts cover every kind the Word reading reports it
/// does not show: two videos, an audio part, a drawing, a media part of no known kind, an embedded
/// object and a diagram.
#[must_use]
pub fn docx_with_all_media() -> Vec<u8> {
    let body = format!(
        "{}{}",
        r#"<w:p><w:r><w:t>Media beside the text</w:t></w:r></w:p>"#, DOCX_PICTURE_PARAGRAPH,
    );
    let rels = docx_rels(&[("rId6", "image", "media/image1.png")]);
    let types = docx_content_types(&[("png", "image/png")], &[]);
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/media/image1.png", &png()),
            (
                "word/media/clip.mp4",
                b"video bytes this reading never shows",
            ),
            (
                "word/media/trailer.rm",
                b"real-media video bytes this reading never shows",
            ),
            (
                "word/media/sound.m4a",
                b"audio bytes this reading never shows",
            ),
            (
                "word/media/vector.emf",
                b"EMF bytes this stack cannot decode",
            ),
            (
                "word/media/payload.bin",
                b"media of no kind this reading names",
            ),
            ("word/embeddings/oleObject1.bin", b"OLE bytes"),
            ("word/diagrams/data1.xml", b"<dgm:dataModel/>"),
        ],
    )
}

/// A Word document stating a video it links to rather than embeds, beside a picture: the link names a
/// file outside the package, so nothing counts it and the page that states it names it.
#[must_use]
pub fn docx_linked_video() -> Vec<u8> {
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t>Media beside the text</w:t></w:r></w:p>"#,
            "{}",
            r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">"#,
            r#"<wp:extent cx="38100" cy="19050"/><wp:docPr id="2" name="Video 1"/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/video">"#,
            r#"<a:videoFile r:link="rId7"/>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        ),
        DOCX_PICTURE_PARAGRAPH,
    );
    let rels = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            "{}",
            r#"<Relationship Id="rId7" "#,
            r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/video" "#,
            r#"Target="file:///clip.mp4" TargetMode="External"/>"#,
            "</Relationships>",
        ),
        docx_rel("rId6", "image", "media/image1.png"),
    );
    let types = docx_content_types(&[("png", "image/png")], &[]);
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[("word/media/image1.png", &png())],
    )
}

/// A Word document with eight distinct pictures, more than the caller's attachment cap: the
/// reading itself returns every one of them.
#[must_use]
pub fn docx_with_many_pictures() -> Vec<u8> {
    let mut body = String::from(r#"<w:p><w:r><w:t>Eight pictures follow</w:t></w:r></w:p>"#);
    let picture = png();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 1..=8 {
        body.push_str(&format!(
            concat!(
                r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="38100" cy="19050"/>"#,
                r#"<wp:docPr id="{}" name="Picture {}"/><a:graphic><a:graphicData>"#,
                r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="{}" name="Picture {}"/>"#,
                r#"<pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId{}"/>"#,
                r#"<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm>"#,
                r#"<a:off x="0" y="0"/><a:ext cx="38100" cy="19050"/></a:xfrm>"#,
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
                r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            ),
            index,
            index,
            index,
            index,
            index + 6,
        ));
        parts.push((format!("word/media/image{index}.png"), picture.clone()));
    }
    let rel_entries: Vec<(String, String, String)> = (1..=8)
        .map(|index| {
            (
                format!("rId{}", index + 6),
                "image".to_owned(),
                format!("media/image{index}.png"),
            )
        })
        .collect();
    let rels: Vec<(&str, &str, &str)> = rel_entries
        .iter()
        .map(|(id, kind, target)| (id.as_str(), kind.as_str(), target.as_str()))
        .collect();
    let refs: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&rels),
        &docx_content_types(&[("png", "image/png")], &[]),
        &refs,
    )
}

// ── xlsx ─────────────────────────────────────────────────────────────────────────────────────

/// The workbook's shared-string table: the cells below index into it, which is the shape every
/// producer writes and the one the table pass rewrites.
const XLSX_SHARED_STRINGS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="5" uniqueCount="5">"#,
    r#"<si><t>Name</t></si>"#,
    r#"<si><t>Value</t></si>"#,
    r#"<si><t>Alpha</t></si>"#,
    r#"<si><t>Beta</t></si>"#,
    r#"<si><t>Merged</t></si>"#,
    r#"</sst>"#,
);

/// The styles part: one bold font and one filled cell format beside the defaults, in the schema's
/// own child order, so a `format_cells` case clones an entry instead of creating a block.
const XLSX_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<fonts count="2">"#,
    r#"<font><sz val="11"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="11"/><name val="Calibri"/></font>"#,
    r#"</fonts>"#,
    r#"<fills count="3">"#,
    r#"<fill><patternFill patternType="none"/></fill>"#,
    r#"<fill><patternFill patternType="gray125"/></fill>"#,
    r#"<fill><patternFill patternType="solid">"#,
    r#"<fgColor rgb="FFFFFF00"/><bgColor indexed="64"/></patternFill></fill>"#,
    r#"</fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="2">"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/>"#,
    r#"</cellXfs>"#,
    r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>"#,
    r#"</styleSheet>"#,
);

/// The first worksheet: the header row (in the bold filled format), two data rows, a merged range
/// whose top-left cell holds its text, and a formula cell with the value it evaluates to.
const XLSX_SHEET_ONE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData>"#,
    r#"<row r="1"><c r="A1" s="1" t="s"><v>0</v></c><c r="B1" s="1" t="s"><v>1</v></c></row>"#,
    r#"<row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>1</v></c></row>"#,
    r#"<row r="3"><c r="A3" t="s"><v>3</v></c><c r="B3"><v>2</v></c></row>"#,
    r#"<row r="5"><c r="A5" t="s"><v>4</v></c></row>"#,
    r#"<row r="6"><c r="A6"><v>3</v></c><c r="B6"><f>SUM(B2:B3)</f><v>3</v></c></row>"#,
    r#"</sheetData>"#,
    r#"<mergeCells count="1"><mergeCell ref="A5:B5"/></mergeCells>"#,
    r#"</worksheet>"#,
);

/// The second worksheet: one cell, so a case can address a sheet by name and tell the two apart.
const XLSX_SHEET_TWO: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Other</t></is></c></row></sheetData>"#,
    r#"</worksheet>"#,
);

/// A valid `.xlsx` with two sheets, a header row in a bold filled format, a merged range and a
/// formula — the input the whole SpreadsheetML edit vocabulary is exercised on.
#[must_use]
pub fn xlsx_basic() -> Vec<u8> {
    xlsx_basic_with_sheet(XLSX_SHEET_ONE)
}

/// The conventional workbook with an element from a namespace the engine does not know beside its
/// first sheet's real cells: content it does not recognise is carried, never read as a cell. The
/// foreign element reuses the local names of a cell and its value, so a reader that matched the
/// local name alone would read it as the sheet's own data.
#[must_use]
pub fn xlsx_foreign_namespace() -> Vec<u8> {
    let sheet = XLSX_SHEET_ONE.replace(
        r#"<row r="1">"#,
        r#"<row r="1"><x:c xmlns:x="urn:example:annotation"><x:v>99</x:v></x:c>"#,
    );
    xlsx_basic_with_sheet(&sheet)
}

/// [`xlsx_basic`]'s package around the first worksheet's bytes.
fn xlsx_basic_with_sheet(sheet_one: &str) -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="First" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Second" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets></workbook>"#,
    );
    let workbook_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"</Relationships>"#,
    );
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
        r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
        r#"<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
        r#"</Types>"#,
    );
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
        r#"</Relationships>"#,
    );
    package(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet_one.as_bytes()),
        ("xl/worksheets/sheet2.xml", XLSX_SHEET_TWO.as_bytes()),
        ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ("xl/sharedStrings.xml", XLSX_SHARED_STRINGS.as_bytes()),
    ])
}

/// A workbook whose `A1` holds `{name}` and `A2` holds `{city}`, both as inline strings — the
/// shape the cell pass reads a whole-cell placeholder out of, and the one its own `fill_cell`
/// writes.
#[must_use]
pub fn xlsx_template() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>{name}</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>{city}</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="People" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
        r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"</Types>"#,
    );
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
        r#"</Relationships>"#,
    );
    package(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])
}

// ── xlsx: the deeper reading surface ────────────────────────────────────────────────────────

/// The content types a workbook's parts carry.
const XLSX_MAIN_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const XLSX_WORKSHEET_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
const XLSX_CHARTSHEET_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml";
const XLSX_DRAWING_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.drawing+xml";
const XLSX_CHART_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const XLSX_SHARED_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml";
const XLSX_STYLES_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml";
const XLSX_METADATA_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml";
const XLSX_COMMENTS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml";
const XLSX_THREADED_TYPE: &str = "application/vnd.ms-excel.threadedcomments+xml";
const XLSX_PERSONS_TYPE: &str = "application/vnd.ms-excel.person+xml";

/// One workbook relationship.
fn xlsx_rel(id: &str, kind: &str, target: &str) -> String {
    format!(
        concat!(
            r#"<Relationship Id="{}" "#,
            r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{}" "#,
            r#"Target="{}"/>"#,
        ),
        id, kind, target,
    )
}

/// A workbook's relationship list from `entries`, in the order given.
fn xlsx_rels(entries: &[(&str, &str, &str)]) -> String {
    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, kind, target) in entries {
        rels.push_str(&xlsx_rel(id, kind, target));
    }
    rels.push_str("</Relationships>");
    rels
}

/// A workbook's `[Content_Types].xml`: the package defaults, the workbook's own override and
/// `overrides` for every part it holds.
fn xlsx_content_types(overrides: &[(&str, &str)]) -> String {
    let mut types = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    ));
    types.push_str(&format!(
        r#"<Override PartName="/xl/workbook.xml" ContentType="{XLSX_MAIN_TYPE}"/>"#
    ));
    for (part, content_type) in overrides {
        types.push_str(&format!(
            r#"<Override PartName="{part}" ContentType="{content_type}"/>"#
        ));
    }
    types.push_str("</Types>");
    types
}

/// A workbook package around `workbook`, whose relationships are `workbook_rels`, whose
/// `[Content_Types].xml` is `content_types`, and which holds `parts` beside them.
fn xlsx_package_around(
    workbook: &str,
    workbook_rels: &str,
    content_types: &str,
    parts: &[(&str, &[u8])],
) -> Vec<u8> {
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
        r#"</Relationships>"#,
    );
    let mut owned: Vec<(String, Vec<u8>)> = vec![
        (
            "[Content_Types].xml".to_owned(),
            content_types.as_bytes().to_vec(),
        ),
        ("_rels/.rels".to_owned(), root_rels.as_bytes().to_vec()),
        ("xl/workbook.xml".to_owned(), workbook.as_bytes().to_vec()),
        (
            "xl/_rels/workbook.xml.rels".to_owned(),
            workbook_rels.as_bytes().to_vec(),
        ),
    ];
    for (name, bytes) in parts {
        owned.push(((*name).to_owned(), bytes.to_vec()));
    }
    let entries: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    package(&entries)
}

// ── xlsx: the edit corpus ───────────────────────────────────────────────────────────────────

/// The workbook every `xlsx_edit` behaviour case runs on: three sheets (one hidden), a defined
/// name of each scope, a drawing with a picture, a chart, a table and a pivot, and every geometry
/// a shift moves.
const XLSX_EDIT_WORKBOOK: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<workbookPr/>"#,
    r#"<bookViews><workbookView activeTab="1" firstSheet="1"/></bookViews>"#,
    r#"<sheets>"#,
    r#"<sheet name="First" sheetId="1" r:id="rId1"/>"#,
    r#"<sheet name="Second" sheetId="2" state="hidden" r:id="rId2"/>"#,
    r#"<sheet name="Third" sheetId="3" r:id="rId3"/>"#,
    r#"</sheets>"#,
    r#"<definedNames>"#,
    r#"<definedName name="Rate">First!$B$1</definedName>"#,
    r#"<definedName name="Local" localSheetId="1">Second!$A$1</definedName>"#,
    r#"<definedName name="ThirdName" localSheetId="2">Third!$A$1</definedName>"#,
    r#"</definedNames>"#,
    r#"</workbook>"#,
);

/// The first worksheet: a merged title, a merged data pair, a formula with a cached value, a
/// qualified formula, a picture anchor target, and one element of every block an edit rewrites.
const XLSX_EDIT_SHEET_ONE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<dimension ref="A1:C12"/>"#,
    r#"<cols><col min="1" max="1" width="12" customWidth="1"/>"#,
    r#"<col min="3" max="3" width="8" customWidth="1"/></cols>"#,
    r#"<sheetData>"#,
    r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>"#,
    r#"<row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>1</v></c></row>"#,
    r#"<row r="3"><c r="A3" t="s"><v>3</v></c><c r="B3"><v>2</v></c></row>"#,
    r#"<row r="4"><c r="B4"><f>SUM(B2:B3)</f><v>3</v></c></row>"#,
    r#"<row r="5"><c r="A5" t="s"><v>4</v></c><c r="B5" t="s"><v>5</v></c></row>"#,
    r#"<row r="6"><c r="C6"><f>First!B2*2</f><v>2</v></c></row>"#,
    r#"<row r="10"><c r="C10" t="s"><v>6</v></c></row>"#,
    r#"</sheetData>"#,
    r#"<mergeCells count="2"><mergeCell ref="A1:B1"/><mergeCell ref="A5:B5"/></mergeCells>"#,
    r#"<conditionalFormatting sqref="B2:B3">"#,
    r#"<cfRule type="cellIs" operator="greaterThan" priority="1" dxfId="0">"#,
    r#"<formula>B2&gt;0</formula></cfRule></conditionalFormatting>"#,
    r#"<dataValidations count="1">"#,
    r#"<dataValidation type="whole" sqref="A2:A3"><formula1>1</formula1></dataValidation>"#,
    r#"</dataValidations>"#,
    r#"<hyperlinks><hyperlink ref="A2" location="First!A1" display="Jump"/></hyperlinks>"#,
    r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>"#,
    r#"<rowBreaks count="1" manualBreakCount="1"><brk id="4" max="16383" man="1"/></rowBreaks>"#,
    r#"<drawing r:id="rId1"/>"#,
    r#"<tableParts count="1"><tablePart r:id="rId2"/></tableParts>"#,
    r#"</worksheet>"#,
);

/// The second worksheet: one cell, so a case can tell the sheets apart by name.
const XLSX_EDIT_SHEET_TWO: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Other</t></is></c></row></sheetData>"#,
    r#"</worksheet>"#,
);

/// The third worksheet: one cell, so a defined name scoped to it has a sheet to name.
const XLSX_EDIT_SHEET_THREE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Third</t></is></c></row></sheetData>"#,
    r#"</worksheet>"#,
);

/// The shared-string table the first sheet's cells index into.
const XLSX_EDIT_SHARED_STRINGS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="7" uniqueCount="7">"#,
    r#"<si><t>Title</t></si>"#,
    r#"<si><t>extra</t></si>"#,
    r#"<si><t>Alpha</t></si>"#,
    r#"<si><t>Beta</t></si>"#,
    r#"<si><t>Merged</t></si>"#,
    r#"<si><t>covered</t></si>"#,
    r#"<si><t>Picture</t></si>"#,
    r#"</sst>"#,
);

/// The drawing the first sheet already declares: one picture anchored from `C10` to `E12`, the
/// shape a picture added beside it must extend rather than replace.
const XLSX_EDIT_DRAWING: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<xdr:twoCellAnchor>"#,
    r#"<xdr:from><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff>"#,
    r#"<xdr:row>9</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>"#,
    r#"<xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff>"#,
    r#"<xdr:row>11</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>"#,
    r#"<xdr:pic>"#,
    r#"<xdr:nvPicPr><xdr:cNvPr id="2" name="Picture 1"/>"#,
    r#"<xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr>"#,
    r#"<xdr:blipFill><a:blip r:embed="rId1"/>"#,
    r#"<a:stretch><a:fillRect/></a:stretch></xdr:blipFill>"#,
    r#"<xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>"#,
    r#"</xdr:pic>"#,
    r#"<xdr:clientData/>"#,
    r#"</xdr:twoCellAnchor>"#,
    r#"</xdr:wsDr>"#,
);

/// A minimal bar chart whose series names the first sheet by its formulas, so a rename or a
/// delete of that sheet leaves a chart series naming the old name.
const XLSX_EDIT_CHART: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<c:chart><c:plotArea><c:barChart>"#,
    r#"<c:barDir val="col"/>"#,
    r#"<c:ser><c:idx val="0"/>"#,
    r#"<c:tx><c:strRef><c:f>First!$A$2:$A$3</c:f></c:strRef></c:tx>"#,
    r#"<c:val><c:numRef><c:f>First!$B$2:$B$3</c:f></c:numRef></c:val>"#,
    r#"</c:ser></c:barChart></c:plotArea></c:chart>"#,
    r#"</c:chartSpace>"#,
);

/// The table the first sheet declares over its data rows.
const XLSX_EDIT_TABLE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"id="1" name="Table1" displayName="Table1" ref="A2:B3">"#,
    r#"<autoFilter ref="A2:B3"/>"#,
    r#"<tableColumns count="2">"#,
    r#"<tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Value"/>"#,
    r#"</tableColumns></table>"#,
);

/// A pivot table part: present under the name the content-changed note keys on.
const XLSX_EDIT_PIVOT_TABLE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<pivotTableDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"name="PivotTable1" cacheId="1"/>"#,
);

/// The pivot cache definition the pivot names.
const XLSX_EDIT_PIVOT_CACHE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"recordCount="0"/>"#,
);

/// The pivot cache records: empty, so the package states the part and no value.
const XLSX_EDIT_PIVOT_RECORDS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<pivotCacheRecords xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="0"/>"#,
);

/// The content types every edit workbook declares: the workbook, its sheets and every part the
/// chart, table and pivot read.
fn xlsx_edit_content_types(workbook_type: &str, media: &[(&str, &str)]) -> String {
    let overrides = [
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet3.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        ("/xl/sharedStrings.xml", XLSX_SHARED_TYPE),
        ("/xl/drawings/drawing1.xml", XLSX_DRAWING_TYPE),
        ("/xl/charts/chart1.xml", XLSX_CHART_TYPE),
        (
            "/xl/tables/table1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml",
        ),
        (
            "/xl/pivotTables/pivotTable1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml",
        ),
        (
            "/xl/pivotCache/pivotCacheDefinition1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml",
        ),
        (
            "/xl/pivotCache/pivotCacheRecords1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml",
        ),
    ];
    let mut content_types = xlsx_content_types(&overrides).replace(XLSX_MAIN_TYPE, workbook_type);
    let mut defaults = String::new();
    for (extension, content_type) in media {
        defaults.push_str(&format!(
            r#"<Default Extension="{extension}" ContentType="{content_type}"/>"#
        ));
    }
    content_types = content_types.replace(
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        &format!(r#"<Default Extension="xml" ContentType="application/xml"/>{defaults}"#),
    );
    content_types
}

/// The edit workbook with `content_types` and whatever `extra` parts the caller adds: three sheets
/// (one hidden), a drawing with a picture, a chart, a table, a pivot, styles and shared strings.
fn xlsx_edit_package(content_types: &str, extra: &[(&'static str, &[u8])]) -> Vec<u8> {
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "worksheet", "worksheets/sheet3.xml"),
        ("rId4", "sharedStrings", "sharedStrings.xml"),
        ("rId5", "styles", "styles.xml"),
    ]);
    let sheet_rels = xlsx_rels(&[
        ("rId1", "drawing", "../drawings/drawing1.xml"),
        ("rId2", "table", "../tables/table1.xml"),
    ]);
    let drawing_rels = xlsx_rels(&[
        ("rId1", "image", "../media/image1.png"),
        ("rId2", "chart", "../charts/chart1.xml"),
    ]);
    let image = png();
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("xl/worksheets/sheet1.xml", XLSX_EDIT_SHEET_ONE.as_bytes()),
        ("xl/worksheets/sheet2.xml", XLSX_EDIT_SHEET_TWO.as_bytes()),
        ("xl/worksheets/sheet3.xml", XLSX_EDIT_SHEET_THREE.as_bytes()),
        ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
        ("xl/drawings/drawing1.xml", XLSX_EDIT_DRAWING.as_bytes()),
        (
            "xl/drawings/_rels/drawing1.xml.rels",
            drawing_rels.as_bytes(),
        ),
        ("xl/media/image1.png", &image),
        ("xl/charts/chart1.xml", XLSX_EDIT_CHART.as_bytes()),
        ("xl/tables/table1.xml", XLSX_EDIT_TABLE.as_bytes()),
        (
            "xl/pivotTables/pivotTable1.xml",
            XLSX_EDIT_PIVOT_TABLE.as_bytes(),
        ),
        (
            "xl/pivotCache/pivotCacheDefinition1.xml",
            XLSX_EDIT_PIVOT_CACHE.as_bytes(),
        ),
        (
            "xl/pivotCache/pivotCacheRecords1.xml",
            XLSX_EDIT_PIVOT_RECORDS.as_bytes(),
        ),
        ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ("xl/sharedStrings.xml", XLSX_EDIT_SHARED_STRINGS.as_bytes()),
    ];
    parts.extend_from_slice(extra);
    xlsx_package_around(XLSX_EDIT_WORKBOOK, &workbook_rels, content_types, &parts)
}

/// The workbook every workbook-edit behaviour case runs on.
#[must_use]
pub fn xlsx_edit() -> Vec<u8> {
    xlsx_edit_package(
        &xlsx_edit_content_types(XLSX_MAIN_TYPE, &[("png", "image/png")]),
        &[],
    )
}

/// The edit workbook plus a macro project and a signature part, so an edit must keep both and the
/// macro-enabled content type.
#[must_use]
pub fn xlsx_macro() -> Vec<u8> {
    let content_types = xlsx_edit_content_types(
        "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
        &[
            ("png", "image/png"),
            ("bin", "application/vnd.ms-office.vbaProject"),
        ],
    )
    .replace(
        "</Types>",
        concat!(
            r#"<Override PartName="/_xmlsignatures/sig1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml"/>"#,
            "</Types>",
        ),
    );
    let signature = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo/></Signature>"#,
    );
    xlsx_edit_package(
        &content_types,
        &[
            ("xl/vbaProject.bin", &[0x00, 0x01, 0x02, 0x03, 0xff]),
            ("_xmlsignatures/sig1.xml", signature.as_bytes()),
        ],
    )
}

/// A workbook of the given sheets, each `(name, hidden, the text its A1 cell holds)`, one
/// worksheet part per sheet, every part well formed.
fn xlsx_sheets(sheets: &[(&str, bool, &str)]) -> Vec<u8> {
    let mut workbook = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
    ));
    let mut rels: Vec<(String, String)> = Vec::new();
    let mut overrides: Vec<(String, &str)> = Vec::new();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for (index, (name, hidden, text)) in sheets.iter().enumerate() {
        let number = index + 1;
        let state = if *hidden { r#" state="hidden""# } else { "" };
        workbook.push_str(&format!(
            r#"<sheet name="{name}" sheetId="{number}"{state} r:id="rId{number}"/>"#
        ));
        rels.push((
            format!("rId{number}"),
            format!("worksheets/sheet{number}.xml"),
        ));
        overrides.push((
            format!("/xl/worksheets/sheet{number}.xml"),
            XLSX_WORKSHEET_TYPE,
        ));
        let sheet = format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
                r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{}</t></is></c></row></sheetData>"#,
                r#"</worksheet>"#,
            ),
            text,
        );
        parts.push((
            format!("xl/worksheets/sheet{number}.xml"),
            sheet.into_bytes(),
        ));
    }
    workbook.push_str("</sheets></workbook>");
    let rel_entries: Vec<(&str, &str, &str)> = rels
        .iter()
        .map(|(id, target)| (id.as_str(), "worksheet", target.as_str()))
        .collect();
    let workbook_rels = xlsx_rels(&rel_entries);
    let content_type_entries: Vec<(&str, &str)> = overrides
        .iter()
        .map(|(part, kind)| (part.as_str(), *kind))
        .collect();
    let content_types = xlsx_content_types(&content_type_entries);
    let part_entries: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    xlsx_package_around(&workbook, &workbook_rels, &content_types, &part_entries)
}

/// A workbook with one visible sheet and one cell: the only-sheet refusal.
#[must_use]
pub fn xlsx_only_sheet() -> Vec<u8> {
    xlsx_sheets(&[("Only", false, "Only")])
}

/// A workbook with one visible sheet beside a hidden one: deleting the visible one is refused.
#[must_use]
pub fn xlsx_one_visible() -> Vec<u8> {
    xlsx_sheets(&[("First", false, "First"), ("Second", true, "Second")])
}

/// A workbook whose two sheets are both hidden: deleting one is allowed.
#[must_use]
pub fn xlsx_all_hidden() -> Vec<u8> {
    xlsx_sheets(&[("HiddenOne", true, "One"), ("HiddenTwo", true, "Two")])
}

/// A one-sheet workbook whose sheet carries `block` where its `<mergeCells>` element goes.
fn xlsx_with_merge_block(block: &str) -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="First" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let sheet = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>One</t></is></c></row></sheetData>"#,
            r#"{block}"#,
            r#"</worksheet>"#,
        ),
        block = block,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// A workbook whose `<mergeCells>` is opened and never closed: the merge read refuses it.
#[must_use]
pub fn xlsx_broken_merges() -> Vec<u8> {
    xlsx_with_merge_block(r#"<mergeCells count="1"><mergeCell ref="A1:B1"/>"#)
}

/// A workbook whose first sheet holds a merge ref no reader can place: a merge into it is refused.
#[must_use]
pub fn xlsx_bad_merge_ref() -> Vec<u8> {
    xlsx_with_merge_block(r#"<mergeCells count="1"><mergeCell ref="zzz"/></mergeCells>"#)
}

/// A workbook whose first sheet opens a `<mergeCell>` and never closes it.
#[must_use]
pub fn xlsx_unclosed_merge_cell() -> Vec<u8> {
    xlsx_with_merge_block(r#"<mergeCells count="1"><mergeCell ref="A1:B1"</mergeCells>"#)
}

/// The basic workbook without one part: what an edit that reaches that part meets as missing.
///
/// Built by re-packaging the basic workbook rather than by repeating its parts, so the two can
/// never drift apart.
#[must_use]
fn xlsx_without_part(missing: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(xlsx_basic())).expect("a package");
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("a part");
        let name = entry.name().expect("a part's name").into_owned();
        if name == missing {
            continue;
        }
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut body).expect("a part's bytes");
        parts.push((name, body));
    }
    let borrowed: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_slice()))
        .collect();
    package(&borrowed)
}

/// A package that declares content types and holds no document, workbook or presentation part, so
/// its family cannot be proved from its content.
#[must_use]
pub fn xlsx_no_family() -> Vec<u8> {
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"</Types>"#,
    );
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#,
    );
    package(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
    ])
}

/// The basic workbook without its `[Content_Types].xml`: a package an edit that rewrites the
/// content types cannot complete, and one no reader can classify.
#[must_use]
pub fn xlsx_no_content_types() -> Vec<u8> {
    xlsx_without_part("[Content_Types].xml")
}

/// A workbook whose first row holds a self-closing empty cell carrying a style, followed by a cell
/// with text: reading the self-closing cell as the start of the next element would swallow it.
#[must_use]
pub fn xlsx_self_closing() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="First" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" s="1"/><c r="B1" t="inlineStr"><is><t>Keep</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>Second</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ],
    )
}

/// The styles part a workbook with dates and an unreproducible format needs: one builtin date
/// format and one format this reader cannot show (a text placeholder).
const XLSX_RICH_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r##"<numFmts count="1"><numFmt numFmtId="164" formatCode="0.00 @"/></numFmts>"##,
    r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="3">"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
    r#"<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
    r#"</cellXfs></styleSheet>"#,
);

/// The worksheet a workbook's cells are read from, carrying every kind of value the deeper
/// surface names: a merged heading with a link, a date, a formula, both booleans, a stored
/// fraction, a formula with no cached value, hidden geometry and one link whose target the sheet
/// does not declare.
const XLSX_RICH_SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<cols><col min="3" max="4" hidden="1"/></cols>"#,
    r#"<sheetData>"#,
    r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Title</t></is></c>"#,
    r#"<c r="B1" t="inlineStr"><is><t>extra</t></is></c>"#,
    r#"<c r="E1" t="inlineStr"><is><t>Отчёт</t></is></c></row>"#,
    r#"<row r="2"><c r="A2" s="1"><v>45306</v></c>"#,
    r#"<c r="B2"><f>SUM(B5:B6)</f><v>3</v></c>"#,
    r#"<c r="C2" t="b"><v>1</v></c>"#,
    r#"<c r="D2" t="b"><v>0</v></c>"#,
    r#"<c r="F2" s="2"><v>1.5</v></c></row>"#,
    r#"<row r="3" hidden="1"><c r="A3"><v>3</v></c></row>"#,
    r#"<row r="4"><c r="A4"><f>1+1</f></c></row>"#,
    r#"<row r="5"><c r="A5"><v>1</v></c></row>"#,
    r#"<row r="6"><c r="A6"><v>2</v></c></row>"#,
    r#"</sheetData>"#,
    r#"<mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells>"#,
    r#"<hyperlinks>"#,
    r#"<hyperlink ref="A1" r:id="rId1"/>"#,
    r#"<hyperlink ref="E1" location="Data!C3" display="Report"/>"#,
    r#"<hyperlink ref="D2" r:id="rId9"/>"#,
    r#"<hyperlink ref="G5" location="Data!A1"/>"#,
    r#"<hyperlink ref="G6" location="Data!A2" display="Jump"/>"#,
    r#"</hyperlinks>"#,
    r#"<drawing r:id="rId2"/>"#,
    r#"</worksheet>"#,
);

/// A workbook with a chart sheet and an embedded chart, two defined names, a hidden sheet of each
/// state, hidden rows and columns, a merged range, a formula, both booleans, a date and a value
/// whose format cannot be reproduced.
#[must_use]
pub fn xlsx_rich() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Data" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Chart1" sheetId="2" r:id="rId2"/>"#,
        r#"<sheet name="Empty" sheetId="3" r:id="rId3"/>"#,
        r#"<sheet name="Hidden" sheetId="4" state="hidden" r:id="rId4"/>"#,
        r#"<sheet name="Secret" sheetId="5" state="VERYHIDDEN" r:id="rId5"/>"#,
        r#"</sheets>"#,
        r#"<definedNames>"#,
        r#"<definedName name="Rate">Data!$B$1</definedName>"#,
        r#"<definedName name="Local" localSheetId="0">Data!$B$2</definedName>"#,
        r#"</definedNames></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "chartsheet", "chartsheets/sheet1.xml"),
        ("rId3", "worksheet", "worksheets/sheet2.xml"),
        ("rId4", "worksheet", "worksheets/sheet3.xml"),
        ("rId5", "worksheet", "worksheets/sheet4.xml"),
        ("rId6", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet3.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet4.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/chartsheets/sheet1.xml", XLSX_CHARTSHEET_TYPE),
        ("/xl/drawings/drawing1.xml", XLSX_DRAWING_TYPE),
        ("/xl/drawings/drawing2.xml", XLSX_DRAWING_TYPE),
        ("/xl/charts/chart1.xml", XLSX_CHART_TYPE),
        ("/xl/charts/chart2.xml", XLSX_CHART_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    let sheet_rels = xlsx_rels(&[
        ("rId1", "hyperlink", "https://example.com/report"),
        ("rId2", "drawing", "../drawings/drawing1.xml"),
    ]);
    let chart_sheet_rels = xlsx_rels(&[("rId1", "drawing", "../drawings/drawing2.xml")]);
    let drawing_rels = xlsx_rels(&[("rId1", "chart", "../charts/chart1.xml")]);
    let drawing_two_rels = xlsx_rels(&[("rId1", "chart", "../charts/chart2.xml")]);
    let empty = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", XLSX_RICH_SHEET.as_bytes()),
            ("xl/worksheets/sheet2.xml", empty.as_bytes()),
            ("xl/worksheets/sheet3.xml", empty.as_bytes()),
            ("xl/worksheets/sheet4.xml", empty.as_bytes()),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                sheet_rels.as_bytes(),
            ),
            (
                "xl/chartsheets/sheet1.xml",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<chartsheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><drawing r:id="rId1"/></chartsheet>"#,
                )
                .as_bytes(),
            ),
            (
                "xl/chartsheets/_rels/sheet1.xml.rels",
                chart_sheet_rels.as_bytes(),
            ),
            (
                "xl/drawings/drawing1.xml",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
                    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                    r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId1"/>"#,
                    r#"</xdr:wsDr>"#,
                )
                .as_bytes(),
            ),
            (
                "xl/drawings/_rels/drawing1.xml.rels",
                drawing_rels.as_bytes(),
            ),
            (
                "xl/drawings/drawing2.xml",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
                    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                    r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId1"/>"#,
                    r#"</xdr:wsDr>"#,
                )
                .as_bytes(),
            ),
            (
                "xl/drawings/_rels/drawing2.xml.rels",
                drawing_two_rels.as_bytes(),
            ),
            (
                "xl/charts/chart1.xml",
                r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strCache><c:pt idx="0"><c:v>Jan</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:cat><c:val><c:numCache><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>20</c:v></c:pt></c:numCache></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#
                    .as_bytes(),
            ),
            (
                "xl/charts/chart2.xml",
                r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Cost</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strCache><c:pt idx="0"><c:v>Jan</c:v></c:pt></c:strCache></c:cat><c:val><c:numCache><c:pt idx="0"><c:v>7</c:v></c:pt></c:numCache></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#
                    .as_bytes(),
            ),
            ("xl/styles.xml", XLSX_RICH_STYLES.as_bytes()),
        ],
    )
}

/// A workbook with a legacy comments part whose author and cell address do not always resolve,
/// and a threaded part with a reply beside it.
#[must_use]
pub fn xlsx_with_comments() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId9", "person", "persons/person.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/comments1.xml", XLSX_COMMENTS_TYPE),
        (
            "/xl/threadedComments/threadedComment1.xml",
            XLSX_THREADED_TYPE,
        ),
        ("/xl/persons/person.xml", XLSX_PERSONS_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="A2"><v>2</v></c>"#,
        r#"<c r="A3"><v>3</v></c></row></sheetData></worksheet>"#,
    );
    let sheet_rels = xlsx_rels(&[
        ("rId1", "comments", "../comments1.xml"),
        (
            "rId2",
            "threadedComment",
            "../threadedComments/threadedComment1.xml",
        ),
    ]);
    let comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<authors><author>Old Author</author></authors><commentList>"#,
        r#"<comment ref="A1" authorId="0"><text>legacy one</text></comment>"#,
        r#"<comment ref="ZZZZ" authorId="0"><text>nowhere</text></comment>"#,
        r#"<comment ref="A2" authorId="9"><text>no author</text></comment>"#,
        r#"</commentList></comments>"#,
    );
    let threaded = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<ThreadedComments xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
        r#"<threadedComment ref="A1" personId="{P1}"><text>threaded one</text></threadedComment>"#,
        r#"<threadedComment ref="A1" personId="{P2}"><text>a reply</text></threadedComment>"#,
        r#"</ThreadedComments>"#,
    );
    let persons = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<personList xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
        r#"<person id="{P1}" displayName="Ivan Petrov"/><person id="{P2}" displayName="Maria"/>"#,
        r#"</personList>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
            ("xl/comments1.xml", comments.as_bytes()),
            (
                "xl/threadedComments/threadedComment1.xml",
                threaded.as_bytes(),
            ),
            ("xl/persons/person.xml", persons.as_bytes()),
        ],
    )
}

/// A workbook whose sheet states its geometry and whose cells carry a legacy comment and a threaded
/// comment: each cell draws the indicator an editor draws in its corner and names the comment's own
/// text as not drawn.
#[must_use]
pub fn xlsx_comment_cell() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Notes" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
        ("rId9", "person", "persons/person.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        ("/xl/comments1.xml", XLSX_COMMENTS_TYPE),
        (
            "/xl/threadedComments/threadedComment1.xml",
            XLSX_THREADED_TYPE,
        ),
        ("/xl/persons/person.xml", XLSX_PERSONS_TYPE),
    ]);
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts count="1"><font><sz val="10"/><name val="Calibri"/></font></fonts>"#,
        r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills>"#,
        r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
        r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
        r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
        r#"</styleSheet>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetFormatPr defaultRowHeight="15"/>"#,
        r#"<cols><col min="1" max="3" width="20" customWidth="1"/></cols>"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>Value</t></is></c>"#,
        r#"<c r="C1" t="inlineStr"><is><t>Notes</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>Legacy comment cell</t></is></c>"#,
        r#"<c r="B2"><v>42</v></c><c r="C2" t="inlineStr"><is><t>quiet</t></is></c></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><is><t>Threaded comment cell</t></is></c>"#,
        r#"<c r="B3"><v>7</v></c><c r="C3" t="inlineStr"><is><t>loud</t></is></c></row>"#,
        r#"<row r="4"><c r="A4" t="inlineStr"><is><t>Total</t></is></c>"#,
        r#"<c r="B4"><f>SUM(B2:B3)</f><v>49</v></c></row>"#,
        r#"</sheetData>"#,
        r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>"#,
        r#"<pageSetup paperSize="1"/>"#,
        r#"</worksheet>"#,
    );
    let sheet_rels = xlsx_rels(&[
        ("rId1", "comments", "../comments1.xml"),
        (
            "rId2",
            "threadedComment",
            "../threadedComments/threadedComment1.xml",
        ),
    ]);
    let comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<authors><author>Anna Petrova</author></authors><commentList>"#,
        r#"<comment ref="B2" authorId="0"><text>Legacy comment on B2</text></comment>"#,
        r#"</commentList></comments>"#,
    );
    let threaded = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<ThreadedComments xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
        r#"<threadedComment ref="B3" personId="{P1}"><text>Threaded comment on B3</text></threadedComment>"#,
        r#"</ThreadedComments>"#,
    );
    let persons = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<personList xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
        r#"<person id="{P1}" displayName="Ivan Petrov"/>"#,
        r#"</personList>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
            ("xl/comments1.xml", comments.as_bytes()),
            (
                "xl/threadedComments/threadedComment1.xml",
                threaded.as_bytes(),
            ),
            ("xl/persons/person.xml", persons.as_bytes()),
            ("xl/styles.xml", styles.as_bytes()),
        ],
    )
}

/// A deck whose one slide carries a comment by a named author.
#[must_use]
pub fn pptx_comment_slide() -> Vec<u8> {
    let shape = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
        r#"<p:spPr><a:xfrm><a:off x="914400" y="914400"/><a:ext cx="4572000" cy="914400"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>"#,
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="2400"/>"#,
        r#"<a:t>Commented slide</a:t></a:r></a:p></p:txBody></p:sp>"#,
    );
    let slide = PptxSlide::new(pptx_slide(shape)).with_rels(pptx_rel(
        "rId5",
        "comments",
        "../comments/comment1.xml",
    ));
    let authors = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:cmAuthorLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cmAuthor id="0" name="Anna Petrova" initials="AP"/>"#,
        r#"</p:cmAuthorLst>"#,
    );
    let comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cm authorId="0" idx="1" dt="2026-01-01T00:00:00"><p:pos x="1" y="2"/>"#,
        r#"<p:text>Needs a shorter title</p:text></p:cm></p:cmLst>"#,
    );
    let types = format!(
        r#"<Override PartName="/ppt/commentAuthors.xml" ContentType="{PPTX_COMMENT_AUTHORS_TYPE}"/><Override PartName="/ppt/comments/comment1.xml" ContentType="{PPTX_LEGACY_COMMENTS_TYPE}"/>"#
    );
    pptx_deck(
        &[slide],
        &pptx_rel("rId7", "commentAuthors", "commentAuthors.xml"),
        &types,
        &[
            ("ppt/commentAuthors.xml", authors.as_bytes()),
            ("ppt/comments/comment1.xml", comments.as_bytes()),
        ],
    )
}

/// A workbook whose shared string table holds one entry while a cell asks for another: the cells
/// it does not provide are counted and said.
#[must_use]
pub fn xlsx_cut_strings() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/sharedStrings.xml", XLSX_SHARED_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="A2" t="s"><v>5</v></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let shared = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">"#,
        r#"<si><t>kept</t></si></sst>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/sharedStrings.xml", shared.as_bytes()),
        ],
    )
}

/// A workbook whose own part is cut after its second sheet: both sheets are still read and the
/// cut is said.
#[must_use]
pub fn xlsx_cut_workbook() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="More" sheetId="2" r:id="rId2"/>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/sheet2.xml", sheet.as_bytes()),
        ],
    )
}

/// A workbook whose own relationship list is cut inside its last tag, after the entry that names its
/// one sheet — at a part name no conventional spelling would reach. A reader that delivers what the
/// list states reads that sheet; one that throws a cut list away for a part it never stated finds no
/// sheet at all, so the two answers tell the halves apart.
#[must_use]
pub fn xlsx_cut_relationships() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/data.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml""#,
    );
    let content_types = xlsx_content_types(&[("/xl/worksheets/data.xml", XLSX_WORKSHEET_TYPE)]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Kept</t></is></c></row></sheetData></worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        workbook_rels,
        &content_types,
        &[("xl/worksheets/data.xml", sheet.as_bytes())],
    )
}

/// A workbook whose own part declares no sheet at all.
#[must_use]
pub fn xlsx_no_sheets() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>"#,
    );
    xlsx_package_around(workbook, &xlsx_rels(&[]), &xlsx_content_types(&[]), &[])
}

/// A workbook whose parts are cut or unreadable in each way the reading names: a broken
/// relationships list beside a broken styles part, and sheets whose own part, relationships,
/// comments or threaded comments cannot be read.
#[must_use]
pub fn xlsx_broken_parts() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Data" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Broken" sheetId="2" r:id="rId2"/>"#,
        r#"<sheet name="BadRels" sheetId="3" r:id="rId3"/>"#,
        r#"<sheet name="BadComments" sheetId="4" r:id="rId4"/>"#,
        r#"<sheet name="BadThread" sheetId="5" r:id="rId5"/>"#,
        r#"</sheets></workbook>"#,
    );
    // The workbook's own list is cut mid-tag, so the parts are read by their conventional names.
    let workbook_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1""#,
    );
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet3.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet4.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet5.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/comments1.xml", XLSX_COMMENTS_TYPE),
        (
            "/xl/threadedComments/threadedComment1.xml",
            XLSX_THREADED_TYPE,
        ),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
    );
    let error_page = b"<html><head><title>404</title></head><body>Not Found</body></html>";
    let comments_rels = xlsx_rels(&[("rId1", "comments", "../comments1.xml")]);
    let threaded_rels = xlsx_rels(&[(
        "rId1",
        "threadedComment",
        "../threadedComments/threadedComment1.xml",
    )]);
    xlsx_package_around(
        workbook,
        workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/sheet2.xml", error_page),
            (
                "xl/worksheets/_rels/sheet3.xml.rels",
                br#"<Relationships><Relationship Id="rId1""#,
            ),
            ("xl/worksheets/sheet3.xml", sheet.as_bytes()),
            (
                "xl/worksheets/_rels/sheet4.xml.rels",
                comments_rels.as_bytes(),
            ),
            ("xl/worksheets/sheet4.xml", sheet.as_bytes()),
            (
                "xl/worksheets/_rels/sheet5.xml.rels",
                threaded_rels.as_bytes(),
            ),
            ("xl/worksheets/sheet5.xml", sheet.as_bytes()),
            ("xl/comments1.xml", error_page),
            ("xl/threadedComments/threadedComment1.xml", error_page),
            ("xl/styles.xml", error_page),
        ],
    )
}

/// A workbook whose one worksheet part is present but not well-formed XML: the sheet is named with
/// its part and fault rather than reported as one the package does not hold.
#[must_use]
pub fn xlsx_malformed_sheet() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    // `sheetData` is closed by `worksheet`, so the part is not well-formed XML.
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData></worksheet></sheetData>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// A workbook whose own part is present but not well-formed XML: the reading is refused with the
/// part and the fault, not with the sentence a file that could not be read answers.
#[must_use]
pub fn xlsx_malformed_workbook() -> Vec<u8> {
    // `sheets` is closed by `workbook`, so the part is not well-formed XML.
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets></workbook></sheets>"#,
    );
    xlsx_package_around(workbook, &xlsx_rels(&[]), &xlsx_content_types(&[]), &[])
}

/// A workbook whose worksheet spells spreadsheetml with another prefix, holding a formula cell whose
/// cached value is stale: the formula pass finds the formula by its namespace, so the cell reads the
/// value the engine computed rather than the one the file states.
#[must_use]
pub fn xlsx_prefixed_formula() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<s:worksheet xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<s:sheetData><s:row r="1">"#,
        r#"<s:c r="A1"><s:v>2</s:v></s:c>"#,
        r#"<s:c r="B1"><s:f>A1*2</s:f><s:v>99</s:v></s:c>"#,
        r#"</s:row></s:sheetData></s:worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// A workbook whose shared-string table is present but not well-formed XML: the page view names the
/// part with the fault it found and draws the sheet with the strings it has, exactly as the reading
/// of the same workbook does.
#[must_use]
pub fn xlsx_malformed_shared_strings() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/sharedStrings.xml", XLSX_SHARED_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1" t="inlineStr"><is><t>kept</t></is></c>"#,
        r#"<c r="B1" t="s"><v>0</v></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    // `si` is closed by `sst`, so the table is not well-formed XML.
    let strings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<si><t>lost</t></sst></si>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/sharedStrings.xml", strings.as_bytes()),
        ],
    )
}

/// A workbook whose styles part is cut inside its last tag: the formats it states are delivered, and
/// both halves name the cut with the part.
#[must_use]
pub fn xlsx_cut_styles() -> Vec<u8> {
    cut_part(xlsx_basic(), "xl/styles.xml")
}

/// A workbook whose shared-string table is cut inside a tag: the string before the cut is read and
/// the cell that reaches past it is counted as lost, rather than the whole table being named
/// malformed.
#[must_use]
pub fn xlsx_cut_shared_strings() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/sharedStrings.xml", XLSX_SHARED_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1" t="s"><v>0</v></c>"#,
        r#"<c r="B1" t="s"><v>1</v></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    // The table stops inside its second `t`: the first string is whole and the second never ends.
    let strings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<si><t>kept</t></si><si><t>los"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/sharedStrings.xml", strings.as_bytes()),
        ],
    )
}

/// A workbook whose column definitions are written late, name a column this reader cannot place
/// and name a range whose end it cannot place: the three losses are counted apart.
#[must_use]
pub fn xlsx_column_definitions() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cols><col min="abc" hidden="1"/><col min="16385" hidden="1"/>"#,
        r#"<col min="2" max="zz" style="1"/><col min="3" max="3" hidden="1"/></cols>"#,
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>"#,
        r#"<cols><col min="4" max="5" hidden="1"/></cols>"#,
        r#"<mergeCells count="2"><mergeCell ref="C3:A1"/><mergeCell/></mergeCells>"#,
        r#"</worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// A workbook declaring far more merged ranges than the reading can mark: the cells before the
/// budget keep their marks and the rest are said.
#[must_use]
pub fn xlsx_range_budget() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let mut sheet = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    );
    for row in 1..=4_096u32 {
        sheet.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}"><v>1</v></c></row>"#
        ));
    }
    sheet.push_str(r#"</sheetData><mergeCells count="8192">"#);
    for _ in 0..8_192u32 {
        sheet.push_str(r#"<mergeCell ref="A1:B1048576"/>"#);
    }
    sheet.push_str("</mergeCells></worksheet>");
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

// ── xlsx: the formula corpus ────────────────────────────────────────────────────────────────

/// The styles part a formula workbook carries: the default format and one builtin date format, so
/// a computed serial shows as the date it names. The part is stated the way the format requires —
/// two fills and the `Normal` cell style — so a reader applies it rather than falling back to its
/// own default.
const XLSX_FORMULA_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="2">"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
    r#"</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
);

/// A workbook of arithmetic, a volatile function, an error, text, a stale cache, a shared formula,
/// a spill, a cross-sheet reference, a converging circular reference, a lookup and two defined
/// names: the formula reading's whole surface in one sheet.
#[must_use]
pub fn xlsx_formulas() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<workbookPr/>"#,
        r#"<sheets>"#,
        r#"<sheet name="Calc" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Lookup" sheetId="2" r:id="rId2"/>"#,
        r#"<sheet name="Volatile" sheetId="3" state="hidden" r:id="rId3"/>"#,
        r#"</sheets>"#,
        r#"<definedNames>"#,
        r#"<definedName name="Rate">Calc!$A$1</definedName>"#,
        r#"<definedName name="LocalRate" localSheetId="1">Lookup!$A$1</definedName>"#,
        r#"</definedNames>"#,
        r#"<calcPr iterate="1" iterateCount="100" iterateDelta="0.001"/>"#,
        r#"</workbook>"#,
    );
    let calc = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1">"#,
        r#"<c r="A1"><v>1</v></c>"#,
        r#"<c r="B1"><f>0.1+0.2</f></c>"#,
        r#"<c r="C1"><f>A1+1</f></c>"#,
        r#"<c r="D1"><f>A1+A2</f><v>99</v></c>"#,
        r#"<c r="E1"><f t="shared" si="0" ref="E1:E3">A1*2</f></c>"#,
        r#"<c r="G1"><f>SEQUENCE(3)</f></c>"#,
        r#"<c r="H1"><f>SUM(A1:A3)</f></c>"#,
        r#"<c r="I1"><f>H1*2</f></c>"#,
        r#"<c r="J1"><f>Lookup!A1+1</f></c>"#,
        r#"<c r="K1"><f>(K1+10)/2</f></c>"#,
        // A defined name the workbook states, read as the reference it stands for.
        r#"<c r="L1"><f>Rate*2</f></c>"#,
        r#"</row>"#,
        r#"<row r="2">"#,
        r#"<c r="A2"><v>2</v></c>"#,
        r#"<c r="B2"><f>1/0</f></c>"#,
        r#"<c r="C2"><f>CONVERT(1,2,3)</f></c>"#,
        r#"<c r="D2"><f>""</f></c>"#,
        r#"<c r="E2"><f t="shared" si="0"/></c>"#,
        r#"</row>"#,
        r#"<row r="3">"#,
        r#"<c r="A3"><f>SUM(A1:A2)</f></c>"#,
        r#"<c r="B3"><f>"a"&amp;"b"</f></c>"#,
        r#"<c r="C3"><f>NOSUCHFUNC(1)</f></c>"#,
        r#"<c r="E3"><f t="shared" si="0"/></c>"#,
        r#"</row>"#,
        r#"<row r="4">"#,
        r#"<c r="B4"><f>IF(A1=1,"yes","no")</f></c>"#,
        r#"<c r="C4" s="1"><f>DATE(2024,2,29)</f></c>"#,
        r#"</row>"#,
        r#"<row r="5">"#,
        r#"<c r="B5"><f>VLOOKUP(41,Lookup!A1:B1,2,FALSE)</f></c>"#,
        r#"<c r="C5"><f>TEXT(C4,"yyyy-mm-dd")</f></c>"#,
        r#"</row>"#,
        // A number in the decade General shows as a whole fifteen-digit value, stated and computed:
        // a display that trims a whole number's zeros prints `1` for the first and `1` for the second.
        r#"<row r="6">"#,
        r#"<c r="A6"><v>100000000000000</v></c>"#,
        r#"<c r="B6"><f>A6*1</f></c>"#,
        r#"</row>"#,
        // An argument's own error is the answer: a key the lookup does not hold answers #N/A, and
        // ROUND over it must state #N/A rather than #VALUE!.
        r#"<row r="7">"#,
        r#"<c r="A7"><f>ROUND(VLOOKUP(99,Lookup!A1:B1,2,FALSE),2)</f></c>"#,
        r#"</row>"#,
        // Excel stores the functions it added after the format's first edition behind `_xlfn.`
        // prefixes, and the implicit-intersection `@` and the spill `#` as calls of their own: a
        // workbook Excel wrote spells them this way, so these are the spellings a reading meets.
        r#"<row r="8">"#,
        r#"<c r="A8"><f>_xlfn._xlws.FILTER(Calc!A1:A3,Calc!A1:A3&gt;1)</f></c>"#,
        r#"<c r="B8"><f>_xlfn.SINGLE(Calc!A1)</f></c>"#,
        r#"<c r="C8"><f>SUM(_xlfn.ANCHORARRAY(G1))</f></c>"#,
        r#"<c r="D8"><f>_xlfn.TEXTJOIN("-",TRUE,Calc!A1:A3)</f></c>"#,
        r#"</row>"#,
        r#"</sheetData>"#,
        r#"</worksheet>"#,
    );
    let lookup = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>41</v></c><c r="B1"><v>42</v></c></row></sheetData>"#,
        r#"</worksheet>"#,
    );
    let volatile = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><f>TODAY()</f></c></row></sheetData>"#,
        r#"</worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "worksheet", "worksheets/sheet3.xml"),
        ("rId4", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet3.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", calc.as_bytes()),
            ("xl/worksheets/sheet2.xml", lookup.as_bytes()),
            ("xl/worksheets/sheet3.xml", volatile.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A workbook counting its dates from 1904, so a date's serial and the year, month and day read
/// back from it are the 1904 system's.
#[must_use]
pub fn xlsx_formulas_dates() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<workbookPr date1904="1"/>"#,
        r#"<sheets><sheet name="Dates" sheetId="1" r:id="rId1"/></sheets>"#,
        r#"</workbook>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1" s="1"><f>DATE(2024,1,1)</f></c>"#,
        r#"<c r="B1"><f>YEAR(A1)&amp;"-"&amp;MONTH(A1)&amp;"-"&amp;DAY(A1)</f></c>"#,
        r#"<c r="C1" s="1"><f>DATE(1904,1,1)</f></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A macro-enabled workbook: an unknown function is a macro function, a function the format
/// defines but the engine lacks is named as that function, and a formula on an XLM macro sheet is
/// named as one.
#[must_use]
pub fn xlsx_formulas_macro() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Calc" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Macro" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets></workbook>"#,
    );
    let calc = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1"><f>MyUDF(1)</f></c>"#,
        r#"<c r="A2"><f>CONVERT(1,2,3)</f></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let macrosheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><f>1+1</f></c></row></sheetData>"#,
        r#"</worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "xlMacrosheet", "macrosheets/sheet1.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        (
            "/xl/macrosheets/sheet1.xml",
            "application/vnd.ms-excel.macrosheet+xml",
        ),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        ("/xl/vbaProject.bin", "application/vnd.ms-office.vbaProject"),
    ])
    .replace(
        XLSX_MAIN_TYPE,
        "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", calc.as_bytes()),
            ("xl/macrosheets/sheet1.xml", macrosheet.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
            ("xl/vbaProject.bin", &[0x00, 0x01, 0x02, 0x03, 0xff]),
        ],
    )
}

/// A workbook whose formula reads another workbook: the package states the external link and its
/// relationship, and the formula names the other book's sheet.
#[must_use]
pub fn xlsx_formulas_external() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Calc" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><f>[Book1.xlsx]Sheet1!A1</f></c></row></sheetData>"#,
        r#"</worksheet>"#,
    );
    let external = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<externalLink xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<externalBook r:id="rId1"><sheetNames><sheetName val="Sheet1"/></sheetNames></externalBook>"#,
        r#"</externalLink>"#,
    );
    let external_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" "#,
        r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath" "#,
        r#"Target="Book1.xlsx" TargetMode="External"/>"#,
        r#"</Relationships>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "externalLink", "externalLinks/externalLink1.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        (
            "/xl/externalLinks/externalLink1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml",
        ),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/externalLinks/externalLink1.xml", external.as_bytes()),
            (
                "xl/externalLinks/_rels/externalLink1.xml.rels",
                external_rels.as_bytes(),
            ),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A workbook whose visible sheet reads a hidden one, and whose second formula is a circular
/// reference in a workbook that does not iterate.
#[must_use]
pub fn xlsx_formulas_hidden() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Visible" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Lookup" sheetId="2" state="hidden" r:id="rId2"/>"#,
        r#"</sheets></workbook>"#,
    );
    let visible = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1"><f>Lookup!A1+1</f></c>"#,
        r#"<c r="B1"><f>B1+1</f></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let lookup = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>41</v></c></row></sheetData>"#,
        r#"</worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", visible.as_bytes()),
            ("xl/worksheets/sheet2.xml", lookup.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// The formula a workbook states to nest past the parser's own depth bound: a chain of brackets
/// around `1`, which is what a generated formula of that shape looks like. The reading states the
/// whole of it, so a test can assert the line it prints rather than a prefix of it.
fn nested_formula() -> String {
    format!("{}1{}", "(".repeat(65), ")".repeat(65))
}

/// A workbook of a what-if data table, a legacy array formula, a spill with and without room, every
/// error a formula can compute, the reasons a formula is uncomputed, and — on the hidden sheet, so
/// no page shows a value that moves — the clock and a random function.
#[must_use]
pub fn xlsx_formulas_tables() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Table" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Array" sheetId="2" r:id="rId2"/>"#,
        r#"<sheet name="Spill" sheetId="3" r:id="rId3"/>"#,
        r#"<sheet name="Errors" sheetId="4" r:id="rId4"/>"#,
        r#"<sheet name="Volatile" sheetId="5" state="hidden" r:id="rId5"/>"#,
        r#"<sheet name="Records" sheetId="6" r:id="rId7"/>"#,
        r#"</sheets>"#,
        r#"<calcPr iterate="1" iterateCount="10" iterateDelta="0.001"/>"#,
        r#"</workbook>"#,
    );
    let table = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>A1*10</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c>"#,
        r#"<c r="B2"><f t="dataTable" ref="B2:B4" dt2D="0" dtr="0" r1="A1"/><v>20</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c>"#,
        r#"<c r="B3"><f t="dataTable" ref="B2:B4" dt2D="0" dtr="0" r1="A1"/><v>30</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>4</v></c>"#,
        r#"<c r="B4"><f t="dataTable" ref="B2:B4" dt2D="0" dtr="0" r1="A1"/><v>40</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    // A table's own sheet, kept apart from the what-if one: a structured reference and a what-if
    // data table are two different things the format calls a table, and a sheet that states both
    // is a shape neither writer produces.
    let records = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="str"><v>Alpha</v></c><c r="B1" t="str"><v>Value</v></c>"#,
        r#"<c r="D1"><f>SUM(Table1)</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>1</v></c><c r="B2"><v>10</v></c>"#,
        r#"<c r="D2"><f>ROWS(Table1)</f></c></row>"#,
        r#"<row r="3"><c r="A3"><v>2</v></c><c r="B3"><v>20</v></c>"#,
        r#"<c r="D3"><f>SUM(Table1[#Data])</f></c></row>"#,
        r#"<row r="4"><c r="A4"><v>3</v></c><c r="B4"><v>30</v></c>"#,
        r#"<c r="D4"><f>COUNT(Table1[#Data])</f></c></row>"#,
        // A structured reference with no column names the whole data body, and `[#All]` the header
        // row too — which `SUM` ignores, since a header is text.
        r#"<row r="5"><c r="D5"><f>SUM(Table1[Value])</f></c></row>"#,
        r#"<row r="6"><c r="D6"><f>SUM(Table1[#All])</f></c></row>"#,
        r#"</sheetData>"#,
        r#"<tableParts count="1"><tablePart r:id="rId1"/></tableParts>"#,
        r#"</worksheet>"#,
    );
    let array = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c>"#,
        r#"<c r="B1"><f t="array" ref="B1:B3">A1:A3*2</f><v>2</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let spill = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><f>SEQUENCE(3)</f></c><c r="C1"><f>SEQUENCE(3)</f></c>"#,
        // A cell that reads the blocked anchor, a total over one and the spill operator over one
        // all answer `#SPILL!`, because the anchor they read could not be placed.
        r#"<c r="D1"><f>C1</f></c><c r="F1"><f>SUM(C1)</f></c><c r="G1"><f>C1#</f></c>"#,
        // An array wider than the sheet has columns: Excel answers `#SPILL!`, because the result
        // cannot be placed, and a page must draw that rather than cells past column XFD.
        r#"<c r="E1"><f>SEQUENCE(1,20000)</f></c></row>"#,
        r#"<row r="2"><c r="C2"><v>99</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    // A formula nested past the parser's own bound: the reason is the depth bound, not a syntax
    // error, and a chain of brackets is what a generated formula of that shape looks like.
    let nested = nested_formula();
    let errors = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<sheetData>"#,
            r#"<row r="1"><c r="A1"><f>1/0</f></c><c r="B1"><f>CONVERT(1,2,3)</f><v>7</v></c></row>"#,
            r#"<row r="2"><c r="A2"><f>NA()</f></c></row>"#,
            r#"<row r="3"><c r="A3"><f>"a"+1</f></c></row>"#,
            r#"<row r="4"><c r="A4"><f>#REF!</f></c></row>"#,
            r#"<row r="5"><c r="A5"><f>SQRT(-1)</f></c></row>"#,
            r#"<row r="6"><c r="A6"><f>NOSUCH()</f></c></row>"#,
            r#"<row r="7"><c r="A7" t="e"><f>FIELD()</f><v>#FIELD!</v></c></row>"#,
            r#"<row r="8"><c r="A8" t="e"><f>1+1</f><v>#CALC!</v></c></row>"#,
            r#"<row r="9"><c r="A9"><f>1+</f></c></row>"#,
            r#"<row r="10"><c r="A10"><f>NOSUCHTABLE[Column]</f></c></row>"#,
            r#"<row r="11"><c r="A11"><f>SEQUENCE(2000000)</f></c></row>"#,
            r#"<row r="12"><c r="A12"><f>A12+1</f></c></row>"#,
            r#"<row r="13"><c r="A13"><f>{nested}</f></c></row>"#,
            r#"</sheetData></worksheet>"#,
        ),
        nested = nested,
    );
    let volatile = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1"><f>TODAY()</f><v>45000</v></c>"#,
        r#"<c r="B1"><f>RAND()</f></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "worksheet", "worksheets/sheet3.xml"),
        ("rId4", "worksheet", "worksheets/sheet4.xml"),
        ("rId5", "worksheet", "worksheets/sheet5.xml"),
        ("rId6", "styles", "styles.xml"),
        ("rId7", "worksheet", "worksheets/sheet6.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet3.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet4.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet5.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet6.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        (
            "/xl/tables/table1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml",
        ),
    ]);
    // The table the `Records` sheet's structured references name: headers in row 1 and three data
    // rows, which is what `Table1`, `Table1[Value]` and `Table1[#Data]` all resolve against.
    let table_part = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"id="1" name="Table1" displayName="Table1" ref="A1:B4">"#,
        r#"<autoFilter ref="A1:B4"/>"#,
        r#"<tableColumns count="2">"#,
        r#"<tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Value"/>"#,
        r#"</tableColumns></table>"#,
    );
    let table_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/>"#,
        r#"</Relationships>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", table.as_bytes()),
            ("xl/worksheets/sheet2.xml", array.as_bytes()),
            ("xl/worksheets/sheet3.xml", spill.as_bytes()),
            ("xl/worksheets/sheet4.xml", errors.as_bytes()),
            ("xl/worksheets/sheet5.xml", volatile.as_bytes()),
            ("xl/worksheets/sheet6.xml", records.as_bytes()),
            ("xl/worksheets/_rels/sheet6.xml.rels", table_rels.as_bytes()),
            ("xl/tables/table1.xml", table_part.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A workbook whose visible sheet reads the clock and a random source, generated here because no
/// operation writes a volatile function.
///
/// Two sheets. `Values`, the visible one, holds what does not move: a number, a formula over it, and
/// a stale cached value the engine must recompute — `F1` states `D1+1` with 99 cached, so a
/// recorded value of 3 for it shows the profile's recalculation was in force. `Volatile`, hidden,
/// holds the five volatile functions — `RAND`, `NOW`, `TODAY`, `RANDBETWEEN` and `RANDARRAY`: a
/// hidden sheet is exported to `xlsx` and printed by no page, so
/// the values are recorded while no page shows them, and a page whose text changed every run would
/// otherwise make the recorded comparison unreproducible. The generated document names those cells,
/// which is what makes the recorded comparison hold a marker for each instead of the value one run
/// happened to compute.
#[must_use]
pub fn xlsx_formulas_volatile() -> Vec<u8> {
    const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const RELATIONSHIPS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let content_types = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
            r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            r#"<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
            r#"</Types>"#,
        ),
        DECLARATION = DECLARATION,
    );
    let package_relationships = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="{RELATIONSHIPS}/officeDocument" Target="xl/workbook.xml"/>"#,
            r#"</Relationships>"#,
        ),
        DECLARATION = DECLARATION,
        RELATIONSHIPS = RELATIONSHIPS,
    );
    let workbook = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<workbook xmlns="{MAIN}" xmlns:r="{RELATIONSHIPS}">"#,
            r#"<sheets>"#,
            r#"<sheet name="Values" sheetId="1" r:id="rId1"/>"#,
            r#"<sheet name="Volatile" sheetId="2" state="hidden" r:id="rId2"/>"#,
            r#"</sheets></workbook>"#,
        ),
        DECLARATION = DECLARATION,
        MAIN = MAIN,
        RELATIONSHIPS = RELATIONSHIPS,
    );
    let workbook_relationships = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="{RELATIONSHIPS}/worksheet" Target="worksheets/sheet1.xml"/>"#,
            r#"<Relationship Id="rId2" Type="{RELATIONSHIPS}/worksheet" Target="worksheets/sheet2.xml"/>"#,
            r#"<Relationship Id="rId3" Type="{RELATIONSHIPS}/styles" Target="styles.xml"/>"#,
            r#"</Relationships>"#,
        ),
        DECLARATION = DECLARATION,
        RELATIONSHIPS = RELATIONSHIPS,
    );
    let values = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<worksheet xmlns="{MAIN}"><sheetData><row r="1">"#,
            r#"<c r="D1"><v>2</v></c>"#,
            r#"<c r="E1"><f>D1*3</f></c>"#,
            r#"<c r="F1"><f>D1+1</f><v>99</v></c>"#,
            r#"</row></sheetData></worksheet>"#,
        ),
        DECLARATION = DECLARATION,
        MAIN = MAIN,
    );
    let volatile = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<worksheet xmlns="{MAIN}"><sheetData><row r="1">"#,
            r#"<c r="A1"><f>RAND()</f></c>"#,
            r#"<c r="B1"><f>NOW()</f></c>"#,
            r#"<c r="C1"><f>TODAY()</f></c>"#,
            r#"<c r="D1"><f>RANDBETWEEN(1,10)</f></c>"#,
            r#"<c r="E1"><f>RANDARRAY(2)</f></c>"#,
            r#"</row></sheetData></worksheet>"#,
        ),
        DECLARATION = DECLARATION,
        MAIN = MAIN,
    );
    let styles = format!(
        concat!(
            r#"{DECLARATION}"#,
            r#"<styleSheet xmlns="{MAIN}">"#,
            r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
            r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills>"#,
            r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
            r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
            r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
            r#"</styleSheet>"#,
        ),
        DECLARATION = DECLARATION,
        MAIN = MAIN,
    );
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", package_relationships.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        (
            "xl/_rels/workbook.xml.rels",
            workbook_relationships.as_bytes(),
        ),
        ("xl/worksheets/sheet1.xml", values.as_bytes()),
        ("xl/worksheets/sheet2.xml", volatile.as_bytes()),
        ("xl/styles.xml", styles.as_bytes()),
    ] {
        writer
            .start_file(name, options)
            .expect("a part name is one a ZIP writer accepts");
        writer
            .write_all(bytes)
            .expect("a part's bytes fit the archive being built");
    }
    writer
        .finish()
        .expect("a ZIP writer closes the archive it built")
        .into_inner()
}

/// The cell metadata part the array workbooks carry: one record, of the dynamic-array type, which is
/// the mark that makes an array formula a dynamic one rather than a legacy one.
const XLSX_DERIVED_METADATA: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:xlrd="http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray">"#,
    r#"<metadataTypes count="1"><metadataType name="XLDAPR" minSupportedVersion="120000" copy="1" pasteAll="1" pasteValues="1" merge="1" splitFirst="1" rowColShift="1" clearFormats="1" clearComments="1" assign="1" coerce="1" cellMeta="1"/></metadataTypes>"#,
    r#"<futureMetadata name="XLDAPR" count="1"><bk><extLst>"#,
    r#"<ext uri="{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}"><xlrd:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext>"#,
    r#"</extLst></bk></futureMetadata>"#,
    r#"<cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata>"#,
    r#"</metadata>"#,
);

/// The styles part [`xlsx_formulas_derived`] carries: the default format and one the reader
/// declines, a text placeholder a numeric value has no display under.
const XLSX_DERIVED_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<numFmts count="1"><numFmt numFmtId="164" formatCode="0.00 @"/></numFmts>"#,
    r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="2">"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
    r#"</cellXfs></styleSheet>"#,
);

/// A workbook whose values are the ones the engine derives rather than the ones the file states.
///
/// `B1` is a legacy array formula entered over `B1:B3` — the shape Excel writes: the anchor states
/// the formula and its rectangle, and the cells of the rectangle state only a value, stale here —
/// they say 40 and 60 where the array computes 4 and 6. A formula that reads a cell of the array
/// reads the computed value, so `C1` is `SUM(B1:B3)` = 12 and each cell's line names the value the
/// file states beside it.
///
/// `D1` is a computed number in a cell whose number format this reader declines — a text
/// placeholder — so its line carries the computed-stored mark rather than a display the file never
/// stated.
///
/// `E1` is a formula whose stored text is the empty string: the file does state a value, and the
/// line names the nothing it states rather than claiming the cell is computed.
///
/// `G1` and `H1` are dynamic arrays — the cell metadata record marks the kind — whose `ref` covers
/// more cells than the result fills: `G1` spills two cells into a five-cell declaration, and `H1`
/// computes one cell under a three-cell one, so both lines name the range the file declares.
///
/// `I1`, `K1`, `L1`, `M1`, `N1`, `O1` and `Q1` are legacy array formulas whose answer fills the
/// whole rectangle they were entered over: a multi-cell result, and a number, a one-cell array, a
/// text and an error that each repeat across it. `O1`'s result is shorter than its rectangle, so the
/// surplus cell carries `#N/A` — which `P1` reads — and `Q1`'s is a two-by-two block that fills its
/// rectangle element by element.
///
/// `J1` is a dynamic array whose `ref` is narrower than its result, and `S1` a dynamic array whose
/// formula answers an error: it fills nothing, so its declaration stands and the cell below it keeps
/// the value the file states, marked as the file's. `T1`'s result is larger than its rectangle, so
/// it is truncated to it.
#[must_use]
pub fn xlsx_formulas_derived() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Array" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1">"#,
        r#"<c r="A1"><v>1</v></c>"#,
        r#"<c r="B1"><f t="array" ref="B1:B3">A1:A3*2</f><v>2</v></c>"#,
        r#"<c r="C1"><f>SUM(B1:B3)</f></c>"#,
        r#"<c r="D1" s="1"><f>SUM(A1:A3)</f></c>"#,
        r#"<c r="E1" t="str"><f>B1&amp;"x"</f><v></v></c>"#,
        // A dynamic array whose `ref` is wider than the result it computes: the range the engine
        // fills is the result's own, the file's own declaration is named beside it, and a cell the
        // declaration covers beyond the result keeps the value the file states.
        r#"<c r="G1" cm="1"><f t="array" ref="G1:G5">{1;2}</f></c>"#,
        // A single-cell dynamic array whose `ref` is wider than the one cell it fills.
        r#"<c r="H1" cm="1"><f t="array" ref="H1:H3">SUM(A1:A3)</f></c>"#,
        // A legacy array formula entered over two cells: the anchor states the rectangle, the cell
        // below states the value it last held, and the engine fills both.
        r#"<c r="I1"><f t="array" ref="I1:I2">A1:A2*2+1</f></c>"#,
        // A dynamic array whose `ref` is narrower than the result it computes: the engine fills the
        // cells its result reaches, and the file's narrower claim is named beside them.
        r#"<c r="J1" cm="1"><f t="array" ref="J1">SEQUENCE(3)</f></c>"#,
        // A legacy array formula whose one answer repeats across the rectangle it was entered over:
        // a number, a one-cell array, a text and an error, each in every cell of its own range.
        r#"<c r="K1"><f t="array" ref="K1:K2">SUM(A1:A3)</f></c>"#,
        r#"<c r="L1"><f t="array" ref="L1:L2">{6}</f></c>"#,
        r#"<c r="M1"><f t="array" ref="M1:M2">A1&amp;"x"</f></c>"#,
        r#"<c r="N1"><f t="array" ref="N1:N2">1/0</f></c>"#,
        // A legacy array whose result is shorter than the rectangle it was entered over: the
        // surplus cell carries `#N/A`, which `P1` reads.
        r#"<c r="O1"><f t="array" ref="O1:O3">{7;8}</f></c>"#,
        r#"<c r="P1"><f>O3+1</f></c>"#,
        // A legacy array whose result is larger than the rectangle it was entered over: it is
        // truncated to the rectangle, so the second element fills the cell below, whose stale value
        // the reading names beside it.
        r#"<c r="T1"><f t="array" ref="T1:T2">{1;2;3}</f></c>"#,
        // A legacy array entered over a block: each cell of the rectangle holds its own element.
        r#"<c r="Q1"><f t="array" ref="Q1:R2">{1,2;3,4}</f></c>"#,
        // A dynamic array whose formula answers an error fills nothing: the declaration stands, and
        // the cell below it keeps the value the file states.
        r#"<c r="S1" cm="1"><f t="array" ref="S1:S2">FILTER(A1:A3,A1:A3&gt;9)</f></c>"#,
        r#"</row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="B2"><v>40</v></c>"#,
        r#"<c r="I2"><v>0</v></c>"#,
        r#"<c r="K2"><v>0</v></c>"#,
        r#"<c r="L2"><v>0</v></c>"#,
        r#"<c r="M2" t="str"><v></v></c>"#,
        r#"<c r="N2"><v>0</v></c>"#,
        r#"<c r="O2"><v>0</v></c>"#,
        r#"<c r="Q2"><v>0</v></c>"#,
        r#"<c r="R2"><v>0</v></c>"#,
        r#"<c r="S2"><v>0</v></c>"#,
        r#"<c r="T2"><v>0</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c><c r="B3"><v>60</v></c><c r="G3"><v>77</v></c>"#,
        r#"<c r="O3"><v>0</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
        ("rId3", "sheetMetadata", "metadata.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        ("/xl/metadata.xml", XLSX_METADATA_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_DERIVED_STYLES.as_bytes()),
            ("xl/metadata.xml", XLSX_DERIVED_METADATA.as_bytes()),
        ],
    )
}

/// A one-sheet workbook whose only formula anchors a dynamic array that answers an error: the array
/// fills nothing, so its declaration stands and the cell below keeps the value the file states —
/// what a page draws where the engine has no value of its own.
#[must_use]
pub fn xlsx_errored_dynamic_array() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" cm="1"><f t="array" ref="A1:A2">FILTER(B1:B3,B1:B3&gt;9)</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>0</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sheetMetadata", "metadata.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/metadata.xml", XLSX_METADATA_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/metadata.xml", XLSX_DERIVED_METADATA.as_bytes()),
        ],
    )
}

/// A one-sheet workbook whose array formula states its rectangle on a cell inside it: the anchor is
/// the rectangle's bottom-right, so each cell of it holds a different element and a formula reading
/// the rectangle sums the same elements the page draws.
#[must_use]
pub fn xlsx_array_anchored_inside_its_rectangle() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>0</v></c><c r="B1"><v>0</v></c><c r="D1"><f>SUM(A1:B2)</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>0</v></c><c r="B2"><f t="array" ref="A1:B2">{1,2;3,4}</f></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// One formula per function family — arithmetic, trigonometry, statistics, text, dates, logic,
/// information, lookup, finance, engineering and the database family — and the two decimal-rounding
/// cases, each on a row of its own, with the values the formulas read on a second sheet.
///
/// Column A names the family in plain text and column B holds the formula. The rows past the
/// families hold the arguments a caller may write an array in — a criteria array, a rank, an index,
/// a lookup value, a stack of choices and a reference that answers one number per row it covers —
/// each of which answers one value per element. Every formula is one the engine computes: none reads
/// a moment, a macro, another workbook or a function outside the manifest.
#[must_use]
pub fn xlsx_formulas_families() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Families" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Data" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets>"#,
        r#"</workbook>"#,
    );
    let families = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="str"><v>Family</v></c><c r="B1" t="str"><v>Formula</v></c>"#,
        r#"<c r="C1" t="str"><v>More</v></c><c r="D1" t="str"><v>Array</v></c>"#,
        // An anchor whose spill the formulas below read: a reference to it is the cell it stands on.
        r#"<c r="H1"><f>SEQUENCE(3)</f></c></row>"#,
        // Column D holds the arrays — a window of the data, its first rows' addresses and a branch
        // that is a range — each spilling into the cells beside or below it.
        r#"<row r="2"><c r="A2" t="str"><v>Maths</v></c><c r="B2"><f>POWER(2,10)</f></c>"#,
        r#"<c r="C2"><f>COUNT(Data!C1:C3)</f></c>"#,
        r#"<c r="D2"><f t="array" ref="D2:D3">_xlfn.TAKE(Data!A1:A4,2)</f></c></row>"#,
        r#"<row r="3"><c r="A3" t="str"><v>Trigonometry</v></c><c r="B3"><f>SIN(PI()/2)</f></c>"#,
        r#"<c r="C3"><f>COUNTBLANK(Data!C1:C3)</f></c></row>"#,
        r#"<row r="4"><c r="A4" t="str"><v>Statistics</v></c>"#,
        r#"<c r="B4"><f>_xlfn.STDEV.P(Data!A1:A4)</f></c>"#,
        r#"<c r="C4"><f>SUM(IF(Data!A1:A4&gt;2,Data!A1:A4,0))</f></c></row>"#,
        // A text format the reading states as the text it builds, not as a number.
        r#"<row r="5"><c r="A5" t="str"><v>Text</v></c>"#,
        r##"<c r="B5"><f>TEXT(1234.5,"#,##0.00")</f></c>"##,
        r#"<c r="C5"><f>SUM(IFERROR(Data!C1:C3,1))</f></c>"#,
        r#"<c r="D5"><f t="array" ref="D5:D6">_xlfn.DROP(Data!A1:A4,2)</f></c></row>"#,
        // The cell's own date format, so the serial the formula answers shows as the day it names.
        r#"<row r="6"><c r="A6" t="str"><v>Dates</v></c>"#,
        r#"<c r="B6" s="1"><f>EDATE(DATE(2024,1,31),1)</f></c>"#,
        r#"<c r="C6"><f>CELL("row",Data!A3)</f></c></row>"#,
        r#"<row r="7"><c r="A7" t="str"><v>Logic</v></c>"#,
        r#"<c r="B7"><f>IF(Data!A1&gt;2,"big","small")</f></c>"#,
        r#"<c r="C7"><f>INFO("numfile")</f></c></row>"#,
        r#"<row r="8"><c r="A8" t="str"><v>Information</v></c>"#,
        r#"<c r="B8"><f>ISNUMBER(Data!A1)</f></c>"#,
        r#"<c r="C8"><f>ERROR.TYPE(Data!C2)</f></c>"#,
        r#"<c r="D8"><f t="array" ref="D8:D9">ADDRESS({1;2},1)</f></c></row>"#,
        r#"<row r="9"><c r="A9" t="str"><v>Lookup</v></c>"#,
        r#"<c r="B9"><f>VLOOKUP(2,Data!A1:B4,2,FALSE)</f></c>"#,
        r#"<c r="C9"><f>SUM({1,"2",3})</f></c></row>"#,
        r#"<row r="10"><c r="A10" t="str"><v>Financial</v></c>"#,
        r#"<c r="B10"><f>PMT(0.05/12,60,-10000)</f></c>"#,
        r#"<c r="C10"><f>GCD(12,18,24)</f></c></row>"#,
        r#"<row r="11"><c r="A11" t="str"><v>Engineering</v></c>"#,
        r#"<c r="B11"><f>DEC2HEX(255)</f></c>"#,
        r#"<c r="C11"><f>LCM(4,6)</f></c>"#,
        r#"<c r="D11"><f t="array" ref="D11:D14">IF(Data!A1&gt;0,Data!A1:A4,0)</f></c></row>"#,
        r#"<row r="12"><c r="A12" t="str"><v>Database</v></c>"#,
        r#"<c r="B12"><f>DSUM(Data!D1:E4,"Amount",Data!G1:G2)</f></c>"#,
        r#"<c r="C12"><f>ROUND(5,-2)</f></c></row>"#,
        // The two cases whose answer depends on how a decimal is held: a value scaled by ten and
        // rounded, and a value rounded to a multiple of ten's power.
        r#"<row r="13"><c r="A13" t="str"><v>Rounding</v></c><c r="B13"><f>ROUND(1.005,2)</f></c>"#,
        r#"<c r="C13"><f>ROUND(123,-16)</f></c></row>"#,
        // The file's own name is the caller's environment, which the engine does not read.
        r#"<row r="14"><c r="A14" t="str"><v>Rounding (multiple)</v></c>"#,
        r#"<c r="B14"><f>MROUND(1.005,0.01)</f></c>"#,
        r#"<c r="C14"><f>CELL("width")</f></c></row>"#,
        // The arguments a caller may write an array in: a criteria array, a rank, an index, a
        // lookup value and a stack of choices each answer one value per element.
        r#"<row r="15"><c r="A15" t="str"><v>Array criteria</v></c>"#,
        r#"<c r="B15"><f>SUM(COUNTIF(Data!A1:A4,{"&gt;1","&gt;2"}))</f></c>"#,
        r#"<c r="C15"><f>SUM(AVERAGEIF(Data!A1:A4,{"&gt;1","&gt;2"}))</f></c></row>"#,
        r#"<row r="16"><c r="A16" t="str"><v>Array rank</v></c>"#,
        r#"<c r="B16"><f>SUM(LARGE(Data!A1:A4,{1,2}))</f></c>"#,
        r#"<c r="C16"><f>SUM(QUARTILE(Data!A1:A4,{1,3}))</f></c></row>"#,
        r#"<row r="17"><c r="A17" t="str"><v>Array index</v></c>"#,
        r#"<c r="B17"><f>SUM(INDEX(Data!A1:A4,{1,2}))</f></c>"#,
        r#"<c r="C17"><f>SUM(MATCH({1,2},Data!A1:A4,0))</f></c></row>"#,
        r#"<row r="18"><c r="A18" t="str"><v>Array lookup</v></c>"#,
        r#"<c r="B18"><f>SUM(VLOOKUP({1,2},Data!A1:B4,2,FALSE))</f></c>"#,
        r#"<c r="C18"><f>SUM(_xlfn.XLOOKUP({1,2},Data!A1:A4,Data!B1:B4))</f></c></row>"#,
        // A reference answers one number per row it covers, and a dynamic one names the same rows.
        r#"<row r="19"><c r="A19" t="str"><v>Row of a range</v></c>"#,
        r#"<c r="B19"><f>SUM(ROW(Data!A1:A4))</f></c>"#,
        r#"<c r="C19"><f>SUM(COLUMN(Data!A1:C1))</f></c></row>"#,
        r#"<row r="20"><c r="A20" t="str"><v>Stacked choice</v></c>"#,
        r#"<c r="B20"><f>SUM(CHOOSE({1;2},Data!A1:A4,Data!B1:B4))</f></c>"#,
        r#"<c r="C20"><f>ROW(INDIRECT("Data!A3"))</f></c></row>"#,
        // An index that names a whole row or column answers that block: the rows stacked down, the
        // columns across, and a lookup's row or column as wide as the array it names.
        r#"<row r="21"><c r="A21" t="str"><v>Array rows</v></c>"#,
        r#"<c r="B21"><f>SUM(INDEX(Data!A1:B4,{1;2}))</f></c>"#,
        r#"<c r="C21"><f>SUM(INDEX(Data!A1:B4,0,{1,2}))</f></c></row>"#,
        r#"<row r="22"><c r="A22" t="str"><v>Array columns of a lookup</v></c>"#,
        r#"<c r="B22"><f>SUM(VLOOKUP(2,Data!A1:B4,{1,2},FALSE))</f></c>"#,
        r#"<c r="C22"><f>SUM(HLOOKUP(10,Data!A1:B4,{1,2},FALSE))</f></c></row>"#,
        r#"<row r="23"><c r="A23" t="str"><v>Array return</v></c>"#,
        r#"<c r="B23"><f>SUM(_xlfn.XLOOKUP(2,Data!A1:A4,Data!A1:B4))</f></c>"#,
        r#"<c r="C23"><f>SUM(_xlfn.XLOOKUP({1,2},Data!A1:A4,Data!A1:B4))</f></c></row>"#,
        // A name a `LET` binds takes what it is given: a range binding is the range, and a binding
        // of an array answers the array rather than its corner.
        r#"<row r="24"><c r="A24" t="str"><v>Let binding</v></c>"#,
        r#"<c r="B24"><f>LET(r,Data!A1:A4,SUM(r))</f></c>"#,
        r#"<c r="C24"><f>LET(r,Data!A1:A4,AVERAGE(r))</f></c></row>"#,
        r#"<row r="25"><c r="A25" t="str"><v>Let array</v></c>"#,
        r#"<c r="B25"><f>SUM(LET(x,Data!A1:A4,x))</f></c>"#,
        r#"<c r="C25"><f>LET(x,Data!A1:A4,SUM(x*2))</f></c>"#,
        r#"<c r="D25"><f t="array" ref="D25:D27">LET(x,Data!A1:A3,x)</f></c></row>"#,
        // An approximate match is the next larger value for a mode of one and the next smaller for
        // minus one, for the lookup and for the position alike.
        r#"<row r="26"><c r="A26" t="str"><v>Approximate lookup</v></c>"#,
        r#"<c r="B26"><f>_xlfn.XLOOKUP(2.5,Data!A1:A4,Data!B1:B4,,1)</f></c>"#,
        r#"<c r="C26"><f>_xlfn.XLOOKUP(2.5,Data!A1:A4,Data!B1:B4,,-1)</f></c></row>"#,
        r#"<row r="27"><c r="A27" t="str"><v>Approximate match</v></c>"#,
        r#"<c r="B27"><f>_xlfn.XMATCH(2.5,Data!A1:A4,1)</f></c>"#,
        r#"<c r="C27"><f>_xlfn.XMATCH(2.5,Data!A1:A4,-1)</f></c></row>"#,
        // A reference to a spill's anchor is the cell, not the array it spills.
        r#"<row r="28"><c r="A28" t="str"><v>Spill anchor</v></c>"#,
        r#"<c r="B28"><f>SUM(H1)</f></c><c r="C28"><f>H1+1</f></c></row>"#,
        // Ranges that do not line up are refused rather than read past, and a sort index is a
        // position rather than an order.
        r#"<row r="29"><c r="A29" t="str"><v>Ranges that do not line up</v></c>"#,
        r#"<c r="B29"><f>SUMIFS(Data!B1:B4,Data!A1:A3,"&gt;1")</f></c>"#,
        r#"<c r="C29"><f>SORT(Data!A1:A4,-1)</f></c></row>"#,
        // A negative multiple rounds by its own rule: `CEILING` away from zero and `FLOOR` toward
        // it.
        r#"<row r="30"><c r="A30" t="str"><v>Negative multiple</v></c>"#,
        r#"<c r="B30"><f>CEILING(-2.5,-1)</f></c><c r="C30"><f>CEILING(-2.1,-1)</f></c>"#,
        r#"<c r="D30"><f>FLOOR(-2.5,-1)</f></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    // The values the formulas read: a column for the statistics and the lookup, and a database with
    // its criteria range beside it, whose `Amount` field holds two values the criteria keeps and one
    // it does not.
    let data = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>10</v></c><c r="C1"><v>1</v></c>"#,
        r#"<c r="D1" t="str"><v>Item</v></c><c r="E1" t="str"><v>Amount</v></c>"#,
        r#"<c r="G1" t="str"><v>Amount</v></c></row>"#,
        // `C` is a column an error sits in, which counting skips and a total refuses.
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="B2"><v>20</v></c>"#,
        r#"<c r="C2" t="e"><v>#DIV/0!</v></c>"#,
        r#"<c r="D2" t="str"><v>alpha</v></c><c r="E2"><v>10</v></c>"#,
        r#"<c r="G2" t="str"><v>&gt;20</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c><c r="B3"><v>30</v></c><c r="C3"><v>3</v></c>"#,
        r#"<c r="D3" t="str"><v>beta</v></c><c r="E3"><v>25</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>4</v></c><c r="B4"><v>40</v></c>"#,
        r#"<c r="D4" t="str"><v>gamma</v></c><c r="E4"><v>30</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", families.as_bytes()),
            ("xl/worksheets/sheet2.xml", data.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// The legacy array formulas: `IF`, `ROUND`, `ABS` and `IFERROR` over the values in `A1:A3` as a
/// block, and the single-cell array formulas that read one — `SUM` and `MAX` over an `IF`, `SUM`
/// over an array constant and over a comparison, and `LOOKUP` over a vector.
///
/// Every formula is one Excel saves as a CSE formula, so its `<f>` states `t="array"` and the range
/// it covers: a block's anchor states the formula and the cells below it are the plain cells Excel
/// leaves behind, which is the shape a reader has to read as the array's own result.
#[must_use]
pub fn xlsx_formulas_arrays() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Arrays" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let arrays = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        // The three values every formula reads, and the block Excel enters once and fills down.
        r#"<row r="1"><c r="A1"><v>1</v></c>"#,
        r#"<c r="C1"><f t="array" ref="C1:C3">IF(A1:A3&gt;1,A1:A3,0)</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="C2"/></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c><c r="C3"/></row>"#,
        r#"<row r="4"><c r="C4"><f t="array" ref="C4">SUM(IF(A1:A3&gt;1,1,0))</f></c></row>"#,
        r#"<row r="5"><c r="C5"><f t="array" ref="C5">MAX(IF(A1:A3&gt;1,A1:A3))</f></c></row>"#,
        r#"<row r="6"><c r="C6"><f t="array" ref="C6:C8">ROUND(A1:A3/3,2)</f></c></row>"#,
        r#"<row r="7"><c r="C7"/></row>"#,
        r#"<row r="8"><c r="C8"/></row>"#,
        r#"<row r="9"><c r="C9"><f t="array" ref="C9:C11">ABS(A1:A3-2)</f></c></row>"#,
        r#"<row r="10"><c r="C10"/></row>"#,
        r#"<row r="11"><c r="C11"/></row>"#,
        r#"<row r="12"><c r="C12"><f t="array" ref="C12:C14">IFERROR(A1:A3/0,1)</f></c></row>"#,
        r#"<row r="13"><c r="C13"/></row>"#,
        r#"<row r="14"><c r="C14"/></row>"#,
        r#"<row r="15"><c r="C15"><f t="array" ref="C15">SUM({TRUE,FALSE,TRUE})</f></c></row>"#,
        r#"<row r="16"><c r="C16"><f t="array" ref="C16">SUM(A1:A3&gt;1)</f></c></row>"#,
        r#"<row r="17"><c r="C17"><f t="array" ref="C17">LOOKUP(2,{1,2,3},{10,20,30})</f></c></row>"#,
        r#"<row r="18"><c r="C18"><f t="array" ref="C18">LOOKUP(2,{1,2,3})</f></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", arrays.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A workbook whose visible sheet holds the clock and a random source: `TODAY` in a date format and
/// `RAND` beside it, with no value the file states for either.
///
/// The instant and the seed are the caller's, so the same bytes answer the same values; the reading
/// that states no instant shows the clock's cell as uncomputed and the renderer draws nothing for
/// it, while a stated one draws the date the moment names.
#[must_use]
pub fn xlsx_volatile_clock() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Clock" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1" s="1"><f>TODAY()</f></c>"#,
        r#"<c r="B1"><f>RAND()</f></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// The manifest's witness workbook: one row block per function the engine implements, on a sheet
/// named `Witnesses`, reading a `Data` sheet that holds every input a witness may use.
///
/// A block is five rows. Its first row states the function's name in `A`, its ordinary call in
/// `B`, one call per shape kind in `C`..`F`, and the array call in `G` as an array formula whose
/// `ref` covers the shape the call answers — so a call that answers an array fills the rows below
/// it and the next witness starts below that.
///
/// [`formulas`](super::formulas) is the table and states what each region of `Data` holds; this
/// builder only lays it out.
#[must_use]
pub fn xlsx_formulas_witnesses() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Witnesses" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Data" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets>"#,
        r#"</workbook>"#,
    );
    let mut witnesses = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="str"><v>Function</v></c><c r="B1" t="str"><v>Call</v></c>"#,
        r#"<c r="C1" t="str"><v>Range</v></c><c r="D1" t="str"><v>Error</v></c>"#,
        r#"<c r="E1" t="str"><v>Omitted</v></c><c r="F1" t="str"><v>Text</v></c>"#,
        r#"<c r="G1" t="str"><v>Array</v></c></row>"#,
    ));
    for (index, witness) in super::formulas::witnesses().iter().enumerate() {
        let first = super::formulas::block_row(index);
        let _ = write!(
            witnesses,
            r#"<row r="{first}"><c r="A{first}" t="str"><v>{}</v></c>"#,
            witness.function
        );
        let _ = write!(
            witnesses,
            r#"<c r="B{first}"><f>{}</f></c>"#,
            escape(&crate::writing::xlsx::stored_formula(witness.call))
        );
        for shape in witness.shapes {
            // The column is the shape's kind, so the sheet states what each call is for.
            let column = crate::support::column_letters(shape.kind.column());
            let _ = write!(
                witnesses,
                r#"<c r="{column}{first}"><f>{}</f></c>"#,
                escape(&crate::writing::xlsx::stored_formula(shape.call))
            );
        }
        if let Some(array) = &witness.array {
            let last = first + array.rows.saturating_sub(1);
            let start = crate::support::column_letters(super::formulas::ARRAY_COLUMN);
            let end_column = crate::support::column_letters(
                super::formulas::ARRAY_COLUMN + usize::try_from(array.cols).unwrap_or(1) - 1,
            );
            let _ = write!(
                witnesses,
                r#"<c r="{start}{first}"><f t="array" ref="{start}{first}:{end_column}{last}">{}</f></c>"#,
                escape(&crate::writing::xlsx::stored_formula(array.call))
            );
        }
        witnesses.push_str("</row>");
    }
    witnesses.push_str("</sheetData></worksheet>");
    // The inputs every witness reads, one region per kind of value: numbers in `A`, `B` and `D`,
    // text in `C`, `H` and `K`, date serials in `E`, logicals in `F`, errors in `G`, a lookup table
    // in `I`..`J`, a horizontal one in `I6`..`L7`, a database and its criteria in `L`..`P`, a sorted
    // vector and its result in `R`..`S`, one formula cell in `T1` for the two functions that read a
    // cell's own text, and a blocked spill anchor in `U1` with the value `7` in `U2` in its way.
    let data = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>10</v></c>"#,
        r#"<c r="C1" t="str"><v>alpha</v></c><c r="D1"><v>0.1</v></c><c r="E1"><v>45292</v></c>"#,
        r#"<c r="F1" t="b"><v>1</v></c><c r="G1" t="e"><v>#DIV/0!</v></c>"#,
        r#"<c r="H1" t="str"><v>2</v></c><c r="I1"><v>1</v></c><c r="J1" t="str"><v>one</v></c>"#,
        r#"<c r="K1" t="str"><v>  padded  </v></c>"#,
        r#"<c r="L1" t="str"><v>Item</v></c><c r="M1" t="str"><v>Amount</v></c>"#,
        r#"<c r="N1" t="str"><v>Qty</v></c><c r="P1" t="str"><v>Amount</v></c>"#,
        r#"<c r="R1"><v>1</v></c><c r="S1"><v>10</v></c>"#,
        r#"<c r="T1"><f>SUM(Data!A1:A2)</f></c><c r="U1"><f>{1;2}</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="B2"><v>20</v></c>"#,
        r#"<c r="C2" t="str"><v>Beta</v></c><c r="D2"><v>0.5</v></c><c r="E2"><v>45293</v></c>"#,
        r#"<c r="F2" t="b"><v>0</v></c><c r="G2" t="e"><v>#N/A</v></c>"#,
        r#"<c r="I2"><v>2</v></c><c r="J2" t="str"><v>two</v></c>"#,
        r#"<c r="K2" t="str"><v>Hello,World</v></c>"#,
        r#"<c r="L2" t="str"><v>alpha</v></c><c r="M2"><v>10</v></c><c r="N2"><v>1</v></c>"#,
        r#"<c r="P2" t="str"><v>&gt;20</v></c><c r="R2"><v>2</v></c><c r="S2"><v>20</v></c><c r="U2"><v>7</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c><c r="B3"><v>30</v></c>"#,
        r#"<c r="C3" t="str"><v>gamma</v></c><c r="D3"><v>0.25</v></c><c r="E3"><v>45294</v></c>"#,
        r#"<c r="G3" t="e"><v>#VALUE!</v></c><c r="H3" t="str"><v>x</v></c>"#,
        r#"<c r="I3"><v>3</v></c><c r="J3" t="str"><v>three</v></c>"#,
        r#"<c r="K3" t="str"><v>abc</v></c>"#,
        r#"<c r="L3" t="str"><v>beta</v></c><c r="M3"><v>25</v></c><c r="N3"><v>2</v></c>"#,
        r#"<c r="R3"><v>3</v></c><c r="S3"><v>30</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>4</v></c><c r="B4"><v>40</v></c>"#,
        r#"<c r="C4" t="str"><v>delta</v></c><c r="D4"><v>1.5</v></c><c r="E4"><v>45300</v></c>"#,
        r#"<c r="I4"><v>4</v></c><c r="J4" t="str"><v>four</v></c>"#,
        r#"<c r="L4" t="str"><v>gamma</v></c><c r="M4"><v>30</v></c><c r="N4"><v>3</v></c></row>"#,
        r#"<row r="6"><c r="I6"><v>1</v></c><c r="J6"><v>2</v></c><c r="K6"><v>3</v></c>"#,
        r#"<c r="L6"><v>4</v></c></row>"#,
        r#"<row r="7"><c r="I7" t="str"><v>one</v></c><c r="J7" t="str"><v>two</v></c>"#,
        r#"<c r="K7" t="str"><v>three</v></c><c r="L7" t="str"><v>four</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", witnesses.as_bytes()),
            ("xl/worksheets/sheet2.xml", data.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A workbook whose two formulas pass the engine's own bounds for a formula's text and for the
/// arguments one call states, so each answers its own reason rather than the syntax sentence.
#[must_use]
pub fn xlsx_formulas_bounds() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Bounds" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let text = crate::vocabulary::vocabulary()
        .engine
        .formula_text_chars_max
        .saturating_add(1);
    let arguments = crate::vocabulary::vocabulary()
        .engine
        .formula_arguments_max
        .saturating_add(1);
    // One formula longer than a cell's formula may be, and one call stating one argument too many.
    let long = "1+".repeat(text / 2) + "1";
    let many = format!(
        "SUM({})",
        std::iter::repeat_n("1", arguments)
            .collect::<Vec<_>>()
            .join(",")
    );
    let sheet = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<sheetData><row r="1"><c r="A1"><f>{long}</f></c><c r="B1"><f>{many}</f></c>"#,
            r#"</row></sheetData></worksheet>"#,
        ),
        long = long,
        many = many,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

/// A workbook whose values, sheet names, defined names and table names spell the format's own
/// escape: `D_x0061_ta` is the sheet `Data`, `_x0031_` is the number one, a defined name and a
/// table's name and column are spelled the same way, and a cell states a stale cache.
///
/// The engine reads every one of them as the characters they spell — the page, the reading and the
/// computation agree — which is what a file written by a program that escapes a character XML cannot
/// hold states, and what a caller's formula spelling the escape reads back as.
#[must_use]
pub fn xlsx_escapes() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="D_x0061_ta" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="T_x0061_bles" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets>"#,
        r#"<definedNames>"#,
        r#"<definedName name="R_x0061_te">D_x0061_ta!$A$1</definedName>"#,
        r#"</definedNames>"#,
        r#"</workbook>"#,
    );
    // The sheet `Data`: a number, a text holding a character XML cannot carry, a formula reading the
    // defined name with a stale cache beside it, a formula reading the text, and a text that spells
    // the escape itself.
    let data = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1"><v>_x0031_</v></c>"#,
        r#"<c r="B1" t="str"><v>a_x0001_b</v></c>"#,
        r#"<c r="C1"><f>R_x0061_te*2</f><v>_x0033_</v></c>"#,
        r#"<c r="D1" t="str"><f>B1&amp;"!"</f></c>"#,
        r#"<c r="E1" t="str"><v>_x005F_x0001_</v></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    // The sheet `Tables`: a table whose name and column spell the escape, and a structured reference
    // that names both.
    let tables = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="str"><v>N_x0061_me</v></c><c r="B1" t="str"><v>Value</v></c>"#,
        r#"<c r="C1"><f>SUM(T_x0061_ble[N_x0061_me])</f></c></row>"#,
        r#"<row r="2"><c r="A2"><v>1</v></c><c r="B2"><v>10</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>2</v></c><c r="B3"><v>20</v></c></row>"#,
        r#"</sheetData>"#,
        r#"<tableParts count="1"><tablePart r:id="rId1"/></tableParts>"#,
        r#"</worksheet>"#,
    );
    let table = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"id="1" name="T_x0061_ble" displayName="T_x0061_ble" ref="A1:B3">"#,
        r#"<autoFilter ref="A1:B3"/>"#,
        r#"<tableColumns count="2">"#,
        r#"<tableColumn id="1" name="N_x0061_me"/><tableColumn id="2" name="Value"/>"#,
        r#"</tableColumns></table>"#,
    );
    let table_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        (
            "/xl/tables/table1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml",
        ),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", data.as_bytes()),
            ("xl/worksheets/sheet2.xml", tables.as_bytes()),
            ("xl/worksheets/_rels/sheet2.xml.rels", table_rels.as_bytes()),
            ("xl/tables/table1.xml", table.as_bytes()),
            ("xl/styles.xml", XLSX_FORMULA_STYLES.as_bytes()),
        ],
    )
}

// ── pptx ─────────────────────────────────────────────────────────────────────────────────────

/// The namespace bindings every PresentationML part is written with.
const PPTX_NAMESPACES: &str = concat!(
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#,
);

/// The shape tree a part with no shapes of its own still needs: the group's non-visual and
/// transform properties are both required children of `p:spTree`.
const PPTX_EMPTY_TREE: &str = concat!(
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
);

/// One slide's shape holding `text` in the placeholder `placeholder` names — `type="title"` for a
/// title, `type="body" idx="1"` for the body a paragraph is appended to.
fn pptx_text_shape(id: u32, name: &str, placeholder: &str, text: &str) -> String {
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{}"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>{}</p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>"#,
            r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r></a:p>"#,
            r#"</p:txBody></p:sp>"#,
        ),
        id,
        name,
        placeholder,
        escape(text),
    )
}

/// `text` with the five XML metacharacters escaped, so a placeholder's braces and a sentence's
/// punctuation both reach the part as text.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// One slide per title: a title placeholder and a body of one paragraph, the shape most of the
/// decks here are built from.
fn pptx_titled_slides(titles: &[&str]) -> Vec<String> {
    titles
        .iter()
        .map(|title| {
            format!(
                "{}{}",
                pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, title),
                pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
            )
        })
        .collect()
}

/// `parts` with each of `slides` written into it under its own part name, with `slide_rels` as its
/// relationships.
fn pptx_push_slides(parts: &mut Vec<(String, Vec<u8>)>, slides: &[String], slide_rels: &str) {
    for (index, shapes) in slides.iter().enumerate() {
        let number = index + 1;
        parts.extend(pptx_slide_parts(
            &format!("ppt/slides/slide{number}.xml"),
            &pptx_slide(shapes),
            slide_rels,
        ));
    }
}

/// One slide part: its shapes, in the order the reader shows them.
fn pptx_slide(shapes: &str) -> String {
    format!(
        "{DECLARATION}<p:sld {PPTX_NAMESPACES}><p:cSld><p:spTree>{PPTX_EMPTY_TREE}{shapes}\
         </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
    )
}

/// A slide layout: the part a slide's relationships name and the one `add_slide` builds a new
/// slide on. It draws nothing, so a slide's text is the slide's own.
///
/// Its title and content placeholders state no frame and no typography, and the master behind it
/// states neither, so a slide built on this layout is framed and styled by the engine itself.
const PPTX_LAYOUT: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
    r#"type="titleOnly" preserve="1"><p:cSld name="Title Only"><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
);

/// A slide master: the theme it draws through and the one layout it offers, which is the entry a
/// slide's `slideLayoutId` relationship has to agree with.
const PPTX_MASTER: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"</p:spTree></p:cSld>"#,
    r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" "#,
    r#"accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" "#,
    r#"hlink="hlink" folHlink="folHlink"/>"#,
    r#"<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>"#,
    r#"<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:titleStyle>"#,
    r#"<p:bodyStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:bodyStyle>"#,
    r#"<p:otherStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:otherStyle></p:txStyles>"#,
    r#"</p:sldMaster>"#,
);

/// A notes master: the part `add_notes` needs before it will create a notes slide for a slide
/// that has none.
const PPTX_NOTES_MASTER: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"</p:spTree></p:cSld>"#,
    r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" "#,
    r#"accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" "#,
    r#"hlink="hlink" folHlink="folHlink"/>"#,
    r#"<p:notesStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:notesStyle></p:notesMaster>"#,
);

/// The theme the master and the notes master draw through. Nothing reads its values, so it holds
/// the one scheme of each kind `a:themeElements` requires and no more.
const PPTX_THEME: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office">"#,
    r#"<a:themeElements>"#,
    r#"<a:clrScheme name="Office">"#,
    r#"<a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>"#,
    r#"<a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>"#,
    r#"<a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>"#,
    r#"<a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2>"#,
    r#"<a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4>"#,
    r#"<a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6>"#,
    r#"<a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink>"#,
    r#"</a:clrScheme>"#,
    r#"<a:fontScheme name="Office">"#,
    r#"<a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>"#,
    r#"<a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>"#,
    r#"</a:fontScheme>"#,
    r#"<a:fmtScheme name="Office">"#,
    r#"<a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>"#,
    r#"<a:lnStyleLst><a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#,
    r#"<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#,
    r#"<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>"#,
    r#"<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle>"#,
    r#"<a:effectStyle><a:effectLst/></a:effectStyle>"#,
    r#"<a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>"#,
    r#"<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>"#,
    r#"</a:fmtScheme>"#,
    r#"</a:themeElements></a:theme>"#,
);

/// The presentation part around `slides` `p:sldId` entries, in the order the reader numbers them,
/// at the default 4:3-and-a-half deck size `create` lays down.
fn pptx_presentation(slide_ids: &str) -> String {
    format!(
        concat!(
            "{}<p:presentation {}>",
            "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>",
            "<p:notesMasterIdLst><p:notesMasterId r:id=\"rId6\"/></p:notesMasterIdLst>",
            "<p:sldIdLst>{}</p:sldIdLst>",
            "<p:sldSz cx=\"9144000\" cy=\"5143500\"/>",
            "<p:notesSz cx=\"6858000\" cy=\"9144000\"/>",
            "</p:presentation>",
        ),
        DECLARATION, PPTX_NAMESPACES, slide_ids,
    )
}

/// The presentation's relationships: the master, the theme, the notes master, then one entry per
/// slide in the order the slide list names them.
fn pptx_presentation_rels(slides: usize) -> String {
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
        r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="notesMasters/notesMaster1.xml"/>"#,
    ));
    for index in 1..=slides {
        rels.push_str(&format!(
            concat!(
                r#"<Relationship Id="rId{}" "#,
                r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" "#,
                r#"Target="slides/slide{}.xml"/>"#,
            ),
            slide_rel_id(index),
            index,
        ));
    }
    rels.push_str("</Relationships>");
    rels
}

/// The relationship id a slide's `p:sldId` names: the deck's masters take `rId1`, `rId2` and
/// `rId6`, so the slides start at `rId3` and the ids stay contiguous below the notes master's.
fn slide_rel_id(number: usize) -> usize {
    number + 2
}

/// A slide's own relationships: the layout it draws through and, for the first slide, its notes
/// part.
fn pptx_slide_rels(notes: bool) -> String {
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    ));
    if notes {
        rels.push_str(
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>"#,
        );
    }
    rels.push_str("</Relationships>");
    rels
}

/// The notes slide of the first slide: the slide-image and notes-body placeholders every notes
/// slide holds, the body carrying `text`.
fn pptx_notes_slide(text: &str) -> String {
    pptx_notes_slide_of(&[text])
}

/// The notes slide of the first slide with one paragraph per text: the slide-image and notes-body
/// placeholders every notes slide holds, the body carrying the paragraphs in order.
fn pptx_notes_slide_of(texts: &[&str]) -> String {
    let paragraphs = texts
        .iter()
        .map(|text| {
            format!(
                r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r></a:p>"#,
                escape(text)
            )
        })
        .collect::<String>();
    format!(
        concat!(
            "{}<p:notes {}><p:cSld><p:spTree>{}",
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>"#,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/>"#,
            r#"<p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp>"#,
            "</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
        ),
        DECLARATION, PPTX_NAMESPACES, PPTX_EMPTY_TREE, paragraphs,
    )
}

/// The notes slide's relationships: back to the slide whose notes it holds, and to the notes
/// master it draws through.
const PPTX_NOTES_SLIDE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="../notesMasters/notesMaster1.xml"/>"#,
    r#"</Relationships>"#,
);

/// A deck around `slides` slide parts, with the layout, master, theme and notes master every deck
/// needs; `notes` is the first slide's notes-slide text, and its part is written only when given.
fn pptx_package(slides: &[String], notes: Option<&str>) -> Vec<u8> {
    pptx_package_around(slides, notes, None)
}

/// The same deck, carrying `font` — the family, the EOT container and the key the deck states for it
/// — as the one face it embeds, when given.
fn pptx_package_around(
    slides: &[String],
    notes: Option<&str>,
    font: Option<(&str, &[u8], [u8; 16])>,
) -> Vec<u8> {
    let ids = (1..=slides.len())
        .map(|number| {
            format!(
                r#"<p:sldId id="{}" r:id="rId{}"/>"#,
                255 + number,
                slide_rel_id(number)
            )
        })
        .collect::<String>();
    let mut presentation = pptx_presentation(&ids);
    let mut presentation_rels = pptx_presentation_rels(slides.len());
    if let Some((family, _, key)) = font {
        let list = format!(
            concat!(
                r#"<p:embeddedFontLst><p:embeddedFont>"#,
                r#"<p:font typeface="{}" pitchFamily="34" charset="0" fontKey="{}"/>"#,
                r#"<p:regular r:id="{}"/></p:embeddedFont></p:embeddedFontLst>"#,
            ),
            escape(family),
            guid_text(&key),
            PPTX_FONT_REL,
        );
        presentation =
            presentation.replace("</p:presentation>", &format!("{list}</p:presentation>"));
        presentation_rels = presentation_rels.replace(
            "</Relationships>",
            &format!(
                concat!(
                    r#"<Relationship Id="{}" "#,
                    r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/font" "#,
                    r#"Target="fonts/font1.fntdata"/></Relationships>"#,
                ),
                PPTX_FONT_REL,
            ),
        );
    }
    let mut content_types = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>"#,
        r#"<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
        r#"<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>"#,
        r#"<Override PartName="/ppt/notesMasters/notesMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml"/>"#,
        r#"<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
    ));
    for number in 1..=slides.len() {
        content_types.push_str(&format!(
            concat!(
                r#"<Override PartName="/ppt/slides/slide{}.xml" "#,
                r#"ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
            ),
            number,
        ));
    }
    if notes.is_some() {
        content_types.push_str(concat!(
            r#"<Override PartName="/ppt/notesSlides/notesSlide1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>"#,
        ));
    }
    if font.is_some() {
        content_types
            .push_str(r#"<Default Extension="fntdata" ContentType="application/x-fontdata"/>"#);
    }
    content_types.push_str("</Types>");

    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#,
        r#"</Relationships>"#,
    );
    let master_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let layout_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let notes_master_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let slide_rels: Vec<String> = (1..=slides.len())
        .map(|number| pptx_slide_rels(number == 1 && notes.is_some()))
        .collect();
    let notes_slide = notes.map(pptx_notes_slide);

    let mut parts: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("ppt/presentation.xml", presentation.as_bytes()),
        (
            "ppt/_rels/presentation.xml.rels",
            presentation_rels.as_bytes(),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", PPTX_LAYOUT.as_bytes()),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            layout_rels.as_bytes(),
        ),
        ("ppt/slideMasters/slideMaster1.xml", PPTX_MASTER.as_bytes()),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            master_rels.as_bytes(),
        ),
        (
            "ppt/notesMasters/notesMaster1.xml",
            PPTX_NOTES_MASTER.as_bytes(),
        ),
        (
            "ppt/notesMasters/_rels/notesMaster1.xml.rels",
            notes_master_rels.as_bytes(),
        ),
        ("ppt/theme/theme1.xml", PPTX_THEME.as_bytes()),
    ];
    // The slide parts are named by the loop rather than spelled out, so a deck of one slide and a
    // deck of three share one layout of the package.
    let slide_parts: Vec<(String, &[u8])> = slides
        .iter()
        .enumerate()
        .map(|(index, xml)| (format!("ppt/slides/slide{}.xml", index + 1), xml.as_bytes()))
        .collect();
    let slide_rel_parts: Vec<(String, &[u8])> = slide_rels
        .iter()
        .enumerate()
        .map(|(index, xml)| {
            (
                format!("ppt/slides/_rels/slide{}.xml.rels", index + 1),
                xml.as_bytes(),
            )
        })
        .collect();
    for (name, bytes) in slide_parts.iter().chain(slide_rel_parts.iter()) {
        parts.push((name, bytes));
    }
    if let Some(xml) = &notes_slide {
        parts.push(("ppt/notesSlides/notesSlide1.xml", xml.as_bytes()));
        parts.push((
            "ppt/notesSlides/_rels/notesSlide1.xml.rels",
            PPTX_NOTES_SLIDE_RELS.as_bytes(),
        ));
    }
    if let Some((_, bytes, _)) = font {
        parts.push(("ppt/fonts/font1.fntdata", bytes));
    }
    package(&parts)
}

/// The relationship id the one face a fixture deck embeds is carried under.
const PPTX_FONT_REL: &str = "rIdFont1";

/// A valid `.pptx` with three slides — a title and a body each, speaker notes on the first — and
/// the layout, master, theme and notes master the slide, notes and presentation edits need.
#[must_use]
pub fn pptx_basic() -> Vec<u8> {
    pptx_package(&pptx_basic_slides(""), Some("Note one"))
}

/// A deck whose own face the package carries: `p:embeddedFontLst` names the family and states the
/// key, the member is the EOT container around the face's program scrambled with that key, and the
/// slide's run is drawn in that family.
///
/// No deck produced by another implementation is committed here: the key is witnessed against the
/// standard's worked example, and this container is one built to the header the standard states.
#[must_use]
pub fn pptx_embedded_face() -> Vec<u8> {
    let family = "Fixture Deck Face";
    let face = drawing_face(family, "Deck face");
    let container = crate::test_support::font::eot(&face, family);
    let member = crate::test_support::font::obfuscate_fntdata(&container, &FIXTURE_KEY);
    let slide = pptx_slide(&format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="838200" y="838200"/><a:ext cx="6858000" cy="1143000"/>"#,
            r#"</a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>"#,
            r#"<a:p><a:r><a:rPr lang="en-US"><a:latin typeface="{}"/></a:rPr><a:t>Deck face</a:t></a:r></a:p>"#,
            r#"</p:txBody></p:sp>"#,
        ),
        family,
    ));
    pptx_package_around(&[slide], None, Some((family, &member, FIXTURE_KEY)))
}

/// The three slides [`pptx_basic`] is built from, with `extra` written into the first slide's shape
/// tree beside its real text.
fn pptx_basic_slides(extra: &str) -> Vec<String> {
    [
        ("First slide", "Alpha body"),
        ("Second slide", "Beta body"),
        ("Third slide", "Gamma body"),
    ]
    .iter()
    .enumerate()
    .map(|(index, (title, body))| {
        // Two shapes a slide: the title takes the even id, the body the odd one after it, so no
        // two shapes of one slide share an id and a case can address either.
        let id = u32::try_from(index).expect("three slides fit a shape id") * 2 + 2;
        pptx_slide(&format!(
            "{}{}{}",
            if index == 0 { extra } else { "" },
            pptx_text_shape(id, "Title", r#"<p:ph type="title"/>"#, title),
            pptx_text_shape(id + 1, "Body", r#"<p:ph type="body" idx="1"/>"#, body),
        ))
    })
    .collect()
}

/// The conventional deck with an element from a namespace the engine does not know beside its first
/// slide's real text: content it does not recognise is carried, never read as a paragraph or a run.
/// The foreign element reuses the local names of a paragraph and its text, so a reader that matched
/// the local name alone would read it as the slide's own prose.
#[must_use]
pub fn pptx_foreign_namespace() -> Vec<u8> {
    let foreign = r#"<x:p xmlns:x="urn:example:annotation"><x:t>not the engine's</x:t></x:p>"#;
    pptx_package(&pptx_basic_slides(foreign), Some("Note one"))
}

/// The deck a real template is: five layouts that state their placeholders and text, a master whose
/// `p:txStyles` state another size for each kind, a colour map and a theme whose scheme names every
/// slot. Its one slide already sits on the first layout, so an edit that adds a slide can be shown
/// to leave it alone.
///
/// The first layout's title states 40 pt where the master's states 44, and the body's bullet text
/// is `accent1`, so a page drawn at the layout's own statement is distinguishable from one drawn at
/// the master's and from one drawn in the engine's default colour. The third layout states two
/// content placeholders, so a slide built on it has a column the bullets do not fill; the fourth
/// states no name, so it can be addressed by its position alone. The fifth styles its title without
/// framing it, so a slide built on it takes the engine's frame and the layout's typography.
#[must_use]
pub fn pptx_layout_deck() -> Vec<u8> {
    pptx_layout_deck_with(PPTX_LAYOUT_DECK_PRESENTATION.as_bytes())
}

/// The layout deck whose presentation names no master: `p:sldMasterIdLst` is optional in
/// `CT_Presentation`, so a package may carry the master and its layout parts while the presentation
/// never names them. Only the presentation's list is removed — the master, its relationships and
/// each layout's own relationships stay — which is a deck PowerPoint itself opens and edits.
#[must_use]
pub fn pptx_unlisted_master_deck() -> Vec<u8> {
    let presentation = PPTX_LAYOUT_DECK_PRESENTATION.replace(
        r#"<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>"#,
        "",
    );
    pptx_layout_deck_with(presentation.as_bytes())
}

/// The layout deck's parts around `presentation`, its presentation part's bytes.
fn pptx_layout_deck_with(presentation: &[u8]) -> Vec<u8> {
    pptx_layout_deck_parts(
        presentation,
        PPTX_LAYOUT_DECK_MASTER.as_bytes(),
        PPTX_LAYOUT_DECK_TITLE_AND_CONTENT.as_bytes(),
        PPTX_LAYOUT_DECK_SLIDE.as_bytes(),
    )
}

/// The layout deck's parts with the presentation, first master, first layout and slide replaced.
fn pptx_layout_deck_parts(
    presentation: &[u8],
    master: &[u8],
    layout: &[u8],
    slide: &[u8],
) -> Vec<u8> {
    let parts: Vec<(&str, &[u8])> = vec![
        (
            "[Content_Types].xml",
            PPTX_LAYOUT_DECK_CONTENT_TYPES.as_bytes(),
        ),
        ("_rels/.rels", PPTX_LAYOUT_DECK_ROOT_RELS.as_bytes()),
        ("ppt/presentation.xml", presentation),
        (
            "ppt/_rels/presentation.xml.rels",
            PPTX_LAYOUT_DECK_PRESENTATION_RELS.as_bytes(),
        ),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            PPTX_LAYOUT_DECK_MASTER_RELS.as_bytes(),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", layout),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            PPTX_LAYOUT_DECK_LAYOUT_RELS.as_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout2.xml",
            PPTX_LAYOUT_DECK_TITLE_ONLY.as_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout2.xml.rels",
            PPTX_LAYOUT_DECK_LAYOUT_RELS.as_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout3.xml",
            PPTX_LAYOUT_DECK_TWO_CONTENT.as_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout3.xml.rels",
            PPTX_LAYOUT_DECK_LAYOUT_RELS.as_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout4.xml",
            PPTX_LAYOUT_DECK_UNNAMED.as_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout4.xml.rels",
            PPTX_LAYOUT_DECK_LAYOUT_RELS.as_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout5.xml",
            PPTX_LAYOUT_DECK_UNFRAMED_TITLE.as_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout5.xml.rels",
            PPTX_LAYOUT_DECK_LAYOUT_RELS.as_bytes(),
        ),
        ("ppt/theme/theme1.xml", PPTX_LAYOUT_DECK_THEME.as_bytes()),
        ("ppt/slides/slide1.xml", slide),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            PPTX_LAYOUT_DECK_SLIDE_RELS.as_bytes(),
        ),
    ];
    package(&parts)
}

const PPTX_LAYOUT_DECK_CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>"#,
    r#"<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>"#,
    r#"<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
    r#"<Override PartName="/ppt/slideLayouts/slideLayout2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
    r#"<Override PartName="/ppt/slideLayouts/slideLayout3.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
    r#"<Override PartName="/ppt/slideLayouts/slideLayout4.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
    r#"<Override PartName="/ppt/slideLayouts/slideLayout5.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
    r#"<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
    r#"<Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
    r#"</Types>"#,
);

const PPTX_LAYOUT_DECK_ROOT_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#,
    r#"</Relationships>"#,
);

const PPTX_LAYOUT_DECK_PRESENTATION: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>"#,
    r#"<p:sldIdLst><p:sldId id="256" r:id="rId3"/></p:sldIdLst>"#,
    r#"<p:sldSz cx="9144000" cy="5143500"/><p:notesSz cx="6858000" cy="9144000"/>"#,
    r#"<p:defaultTextStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill>"#,
    r#"<a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr>"#,
    r#"</a:lvl1pPr></p:defaultTextStyle></p:presentation>"#,
);

const PPTX_LAYOUT_DECK_PRESENTATION_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>"#,
    r#"</Relationships>"#,
);

const PPTX_LAYOUT_DECK_MASTER: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"</p:spTree></p:cSld>"#,
    r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" "#,
    r#"accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" "#,
    r#"hlink="hlink" folHlink="folHlink"/>"#,
    r#"<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/>"#,
    r#"<p:sldLayoutId id="2147483650" r:id="rId2"/>"#,
    r#"<p:sldLayoutId id="2147483651" r:id="rId4"/>"#,
    r#"<p:sldLayoutId id="2147483652" r:id="rId5"/>"#,
    r#"<p:sldLayoutId id="2147483653" r:id="rId6"/></p:sldLayoutIdLst>"#,
    r#"<p:txStyles>"#,
    r#"<p:titleStyle><a:lvl1pPr><a:defRPr sz="4400" b="1"><a:solidFill>"#,
    r#"<a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr>"#,
    r#"</a:lvl1pPr></p:titleStyle>"#,
    r#"<p:bodyStyle><a:lvl1pPr><a:defRPr sz="2200"><a:solidFill>"#,
    r#"<a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr>"#,
    r#"</a:lvl1pPr></p:bodyStyle>"#,
    r#"<p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"/></a:lvl1pPr></p:otherStyle>"#,
    r#"</p:txStyles></p:sldMaster>"#,
);

const PPTX_LAYOUT_DECK_MASTER_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout2.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
    r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout3.xml"/>"#,
    r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout4.xml"/>"#,
    r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout5.xml"/>"#,
    r#"</Relationships>"#,
);

const PPTX_LAYOUT_DECK_LAYOUT_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#,
    r#"</Relationships>"#,
);

const PPTX_LAYOUT_DECK_TITLE_AND_CONTENT: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
    r#"type="obj" preserve="1"><p:cSld name="Title and Content"><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    // The title states 40 pt where the master's title style states 44, so a page drawn at the
    // layout's own statement is distinguishable from one drawn at the master's.
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="365125"/><a:ext cx="7772400" cy="1325563"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr anchor="b"/><a:lstStyle><a:lvl1pPr algn="l"><a:defRPr sz="4000" b="1">"#,
    r#"<a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/>"#,
    r#"</a:defRPr></a:lvl1pPr></a:lstStyle><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Content Placeholder 2"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="1825625"/><a:ext cx="7772400" cy="2387600"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr marL="285750" indent="-285750">"#,
    r#"<a:buChar char="&#8226;"/><a:defRPr sz="2000"><a:solidFill><a:schemeClr val="accent1"/>"#,
    r#"</a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></a:lstStyle>"#,
    r#"<a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
);

const PPTX_LAYOUT_DECK_TITLE_ONLY: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
    r#"type="titleOnly" preserve="1"><p:cSld name="Title Only"><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="365125"/><a:ext cx="7772400" cy="1325563"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr anchor="b"/><a:lstStyle><a:lvl1pPr algn="l"><a:defRPr sz="4000" b="1">"#,
    r#"<a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/>"#,
    r#"</a:defRPr></a:lvl1pPr></a:lstStyle><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
);

const PPTX_LAYOUT_DECK_TWO_CONTENT: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
    r#"type="twoObj" preserve="1"><p:cSld name="Two Content"><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="365125"/><a:ext cx="7772400" cy="1325563"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr anchor="b"/><a:lstStyle><a:lvl1pPr algn="l"><a:defRPr sz="4000" b="1">"#,
    r#"<a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/>"#,
    r#"</a:defRPr></a:lvl1pPr></a:lstStyle><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    // Two content placeholders, each stating the same bullet the first layout's one states, so a
    // slide built here has a second column the bullets do not fill.
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Content Placeholder 2"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="1825625"/><a:ext cx="3810000" cy="2387600"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr marL="285750" indent="-285750">"#,
    r#"<a:buChar char="&#8226;"/><a:defRPr sz="2000"><a:solidFill><a:schemeClr val="accent1"/>"#,
    r#"</a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></a:lstStyle>"#,
    r#"<a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="4" name="Content Placeholder 3"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph idx="2"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="4572000" y="1825625"/><a:ext cx="3810000" cy="2387600"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr marL="285750" indent="-285750">"#,
    r#"<a:buChar char="&#8226;"/><a:defRPr sz="2000"><a:solidFill><a:schemeClr val="accent1"/>"#,
    r#"</a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></a:lstStyle>"#,
    r#"<a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
);

/// A layout the deck gives no name: it states its placeholders like the first one, and nothing else
/// says what it is called, so the reading prints it as `(no name)` and a caller addresses it by its
/// position.
const PPTX_LAYOUT_DECK_UNNAMED: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
    r#"type="obj" preserve="1"><p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="365125"/><a:ext cx="7772400" cy="1325563"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr anchor="b"/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p>"#,
    r#"</p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Content Placeholder 2"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="1825625"/><a:ext cx="7772400" cy="2387600"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
);

/// A layout that styles its title without framing it: the title's `p:spPr` states no `a:xfrm` and
/// its `a:lstStyle` states 30 pt bold `accent1`, so a slide built on it takes the engine's frame and
/// inherits the layout's own typography. Its content placeholder is the first layout's, framed.
const PPTX_LAYOUT_DECK_UNFRAMED_TITLE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
    r#"type="obj" preserve="1"><p:cSld name="Unframed Title"><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr><a:defRPr sz="3000" b="1">"#,
    r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:latin typeface="+mj-lt"/>"#,
    r#"</a:defRPr></a:lvl1pPr></a:lstStyle><a:p><a:endParaRPr lang="en-US"/></a:p>"#,
    r#"</p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Content Placeholder 2"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="838200" y="1825625"/><a:ext cx="7772400" cy="2387600"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln/></p:spPr>"#,
    r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr marL="285750" indent="-285750">"#,
    r#"<a:buChar char="&#8226;"/><a:defRPr sz="2000"><a:solidFill><a:schemeClr val="accent1"/>"#,
    r#"</a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></a:lstStyle>"#,
    r#"<a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
);

const PPTX_LAYOUT_DECK_THEME: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office">"#,
    r#"<a:themeElements>"#,
    r#"<a:clrScheme name="Office">"#,
    r#"<a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>"#,
    r#"<a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>"#,
    r#"<a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>"#,
    r#"<a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2>"#,
    r#"<a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4>"#,
    r#"<a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6>"#,
    r#"<a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink>"#,
    r#"</a:clrScheme>"#,
    r#"<a:fontScheme name="Office">"#,
    r#"<a:majorFont><a:latin typeface="Helvetica"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>"#,
    r#"<a:minorFont><a:latin typeface="Helvetica"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>"#,
    r#"</a:fontScheme>"#,
    r#"<a:fmtScheme name="Office">"#,
    r#"<a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>"#,
    r#"<a:lnStyleLst><a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#,
    r#"<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#,
    r#"<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>"#,
    r#"<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle>"#,
    r#"<a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>"#,
    r#"<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>"#,
    r#"</a:fmtScheme>"#,
    r#"</a:themeElements></a:theme>"#,
);

const PPTX_LAYOUT_DECK_SLIDE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
    r#"<p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
    r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#,
    r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/>"#,
    r#"<a:t>Existing slide</a:t></a:r></a:p></p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Content Placeholder 2"/>"#,
    r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>"#,
    r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/>"#,
    r#"<a:t>Existing body</a:t></a:r></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
);

const PPTX_LAYOUT_DECK_SLIDE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    r#"</Relationships>"#,
);

/// A deck with one slide whose body text is `Hello {name}`, the sample `docxtemplater` fills: one
/// run, one placeholder, so the fill's difference is the value's.
#[must_use]
pub fn pptx_template() -> Vec<u8> {
    let slide = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Greeting"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Hello {name}"),
    ));
    pptx_package(&[slide], None)
}

// ── pptx: the deeper reading surface ────────────────────────────────────────────────────────

/// One slide of a richer deck: its part's XML, the relationships it adds past its layout and
/// notes, and its speaker notes when it has any.
struct PptxSlide {
    xml: String,
    rels_extra: String,
    notes: Option<String>,
}

impl PptxSlide {
    fn new(xml: String) -> Self {
        Self {
            xml,
            rels_extra: String::new(),
            notes: None,
        }
    }

    fn with_rels(mut self, rels: String) -> Self {
        self.rels_extra = rels;
        self
    }

    fn with_notes(mut self, notes: &str) -> Self {
        self.notes = Some(notes.to_owned());
        self
    }
}

/// One relationship of a presentation part: `kind` is a relationship kind under the officeDocument
/// namespace, or a full type URL when it names a namespace of its own.
fn pptx_rel(id: &str, kind: &str, target: &str) -> String {
    let url = if kind.contains("://") {
        kind.to_owned()
    } else {
        format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}")
    };
    format!(r#"<Relationship Id="{id}" Type="{url}" Target="{target}"/>"#)
}

/// The content types of a presentation part.
const PPTX_SLIDE_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
const PPTX_NOTES_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
const PPTX_CHART_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const PPTX_LEGACY_COMMENTS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.comments+xml";
const PPTX_MODERN_COMMENTS_TYPE: &str = "application/vnd.ms-powerpoint.comments+xml";
const PPTX_COMMENT_AUTHORS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";
const PPTX_MODERN_AUTHORS_TYPE: &str = "application/vnd.ms-powerpoint.authors+xml";

/// A presentation part's relationship list: the master, theme and notes master, then one entry
/// per slide, then `extra`.
fn pptx_presentation_rels_with(slides: usize, extra: &str) -> String {
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
        r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="notesMasters/notesMaster1.xml"/>"#,
    ));
    for index in 1..=slides {
        rels.push_str(&format!(
            concat!(
                r#"<Relationship Id="rId{}" "#,
                r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" "#,
                r#"Target="slides/slide{}.xml"/>"#,
            ),
            slide_rel_id(index),
            index,
        ));
    }
    rels.push_str(extra);
    rels.push_str("</Relationships>");
    rels
}

/// A slide's relationships: its layout, its notes when it has any, then `extra`.
fn pptx_slide_rels_with(notes: bool, extra: &str) -> String {
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    ));
    if notes {
        rels.push_str(
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>"#,
        );
    }
    rels.push_str(extra);
    rels.push_str("</Relationships>");
    rels
}

/// A deck around `slides`, with the layout, master, theme and notes master every deck needs, the
/// presentation relationships `presentation_extra` beside them, `content_extra` content types,
/// and `parts` beside the slides.
fn pptx_deck(
    slides: &[PptxSlide],
    presentation_extra: &str,
    content_extra: &str,
    parts: &[(&str, &[u8])],
) -> Vec<u8> {
    let ids = (1..=slides.len())
        .map(|number| {
            format!(
                r#"<p:sldId id="{}" r:id="rId{}"/>"#,
                255 + number,
                slide_rel_id(number)
            )
        })
        .collect::<String>();
    let presentation = pptx_presentation(&ids);
    let presentation_rels = pptx_presentation_rels_with(slides.len(), presentation_extra);
    let mut content_types = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>"#,
        r#"<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
        r#"<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>"#,
        r#"<Override PartName="/ppt/notesMasters/notesMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml"/>"#,
        r#"<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
    ));
    for number in 1..=slides.len() {
        content_types.push_str(&format!(
            r#"<Override PartName="/ppt/slides/slide{number}.xml" ContentType="{PPTX_SLIDE_TYPE}"/>"#
        ));
        if slides[number - 1].notes.is_some() {
            content_types.push_str(&format!(
                r#"<Override PartName="/ppt/notesSlides/notesSlide{number}.xml" ContentType="{PPTX_NOTES_TYPE}"/>"#
            ));
        }
    }
    content_types.push_str(content_extra);
    content_types.push_str("</Types>");

    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#,
        r#"</Relationships>"#,
    );
    let master_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let layout_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let notes_master_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
        r#"</Relationships>"#,
    );

    let mut owned: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_owned(), content_types.into_bytes()),
        ("_rels/.rels".to_owned(), root_rels.as_bytes().to_vec()),
        ("ppt/presentation.xml".to_owned(), presentation.into_bytes()),
        (
            "ppt/_rels/presentation.xml.rels".to_owned(),
            presentation_rels.into_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".to_owned(),
            PPTX_LAYOUT.as_bytes().to_vec(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_owned(),
            layout_rels.as_bytes().to_vec(),
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_owned(),
            PPTX_MASTER.as_bytes().to_vec(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_owned(),
            master_rels.as_bytes().to_vec(),
        ),
        (
            "ppt/notesMasters/notesMaster1.xml".to_owned(),
            PPTX_NOTES_MASTER.as_bytes().to_vec(),
        ),
        (
            "ppt/notesMasters/_rels/notesMaster1.xml.rels".to_owned(),
            notes_master_rels.as_bytes().to_vec(),
        ),
        (
            "ppt/theme/theme1.xml".to_owned(),
            PPTX_THEME.as_bytes().to_vec(),
        ),
    ];
    for (index, slide) in slides.iter().enumerate() {
        let number = index + 1;
        owned.push((
            format!("ppt/slides/slide{number}.xml"),
            slide.xml.clone().into_bytes(),
        ));
        owned.push((
            format!("ppt/slides/_rels/slide{number}.xml.rels"),
            pptx_slide_rels_with(slide.notes.is_some(), &slide.rels_extra).into_bytes(),
        ));
        if let Some(notes) = &slide.notes {
            owned.push((
                format!("ppt/notesSlides/notesSlide{number}.xml"),
                pptx_notes_slide(notes).into_bytes(),
            ));
            owned.push((
                format!("ppt/notesSlides/_rels/notesSlide{number}.xml.rels"),
                format!(
                    concat!(
                        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
                        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide{}.xml"/>"#,
                        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="../notesMasters/notesMaster1.xml"/>"#,
                        r#"</Relationships>"#,
                    ),
                    number,
                )
                .into_bytes(),
            ));
        }
    }
    for (name, bytes) in parts {
        owned.push(((*name).to_owned(), bytes.to_vec()));
    }
    let entries: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    package(&entries)
}

/// A deck whose one slide holds a plain rectangle with a solid fill and a solid outline: the
/// shape the comparison record's painted areas and strokes are exercised with.
#[must_use]
pub fn pptx_shape_fills_outlines() -> Vec<u8> {
    let shape = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Rectangle 3"/>"#,
        r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
        r#"<a:xfrm><a:off x="1270000" y="1905000"/><a:ext cx="3810000" cy="2857500"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
        r#"<a:solidFill><a:srgbClr val="2E74B5"/></a:solidFill>"#,
        r#"<a:ln w="19050"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln>"#,
        r#"</p:spPr></p:sp>"#,
    );
    let slide = pptx_slide(shape);
    pptx_deck(&[PptxSlide::new(slide)], "", "", &[])
}

/// A deck whose one slide holds a picture cropped on its left side: its box is the same as any
/// picture's, and what it shows is what the reference crops to.
#[must_use]
pub fn pptx_cropped_picture() -> Vec<u8> {
    let picture = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Picture"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:srcRect l="25000" t="0" r="0" b="0"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="822960" y="1143000"/>"#,
        r#"<a:ext cx="7315200" cy="4572000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    let slide = PptxSlide::new(pptx_slide(picture)).with_rels(pptx_rel(
        "rId4",
        "image",
        "../media/image1.png",
    ));
    pptx_deck(
        &[slide],
        "",
        r#"<Override PartName="/ppt/media/image1.png" ContentType="image/png"/>"#,
        &[("ppt/media/image1.png", &png())],
    )
}

/// A deck whose one slide holds a picture cropped outward on every side: its box is the stated
/// frame and the empty margin stands inside it.
#[must_use]
pub fn pptx_outset_picture() -> Vec<u8> {
    let picture = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Outset"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:srcRect l="-25000" t="-25000" r="-25000" b="-25000"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="914400" y="1143000"/>"#,
        r#"<a:ext cx="2743200" cy="1828800"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    pptx_picture_slide(picture, "media/image1.png", &png(), "image/png")
}

/// One picture slide with the stated picture markup, media part and content type.
fn pptx_picture_slide(pictures: &str, media: &str, bytes: &[u8], content_type: &str) -> Vec<u8> {
    let target = format!("../{media}");
    let slide = PptxSlide::new(pptx_slide(pictures)).with_rels(pptx_rel("rId4", "image", &target));
    let types = format!(r#"<Override PartName="/ppt/{media}" ContentType="{content_type}"/>"#);
    let path = format!("ppt/{media}");
    pptx_deck(&[slide], "", &types, &[(&path, bytes)])
}

/// A deck with one picture mirrored horizontally and one vertically.
#[must_use]
pub fn pptx_flipped_picture() -> Vec<u8> {
    let picture = |id: u32, flip: &str, x: u32| {
        format!(
            concat!(
                r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture {id}"/>"#,
                r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
                r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
                r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
                r#"<p:spPr><a:xfrm {flip}><a:off x="{x}" y="1143000"/>"#,
                r#"<a:ext cx="2743200" cy="1828800"/></a:xfrm>"#,
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
            ),
            id = id,
            flip = flip,
            x = x
        )
    };
    let pictures = format!(
        "{}{}",
        picture(3, r#"flipH="1""#, 914400),
        picture(4, r#"flipV="1""#, 4572000),
    );
    pptx_picture_slide(&pictures, "media/image1.png", &png(), "image/png")
}

/// A deck with one picture turned a third of a turn.
#[must_use]
pub fn pptx_rotated_picture() -> Vec<u8> {
    let pictures = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Turned"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm rot="1800000"><a:off x="2286000" y="1600200"/>"#,
        r#"<a:ext cx="2743200" cy="1828800"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    pptx_picture_slide(pictures, "media/image1.png", &png(), "image/png")
}

/// A deck with one picture drawn at a fifth of its opacity.
#[must_use]
pub fn pptx_transparent_picture() -> Vec<u8> {
    let pictures = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Watermark"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"><a:alphaModFix amt="20000"/></a:blip>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="914400" y="1143000"/>"#,
        r#"<a:ext cx="4572000" cy="2743200"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    pptx_picture_slide(pictures, "media/image1.png", &png(), "image/png")
}

/// A deck with one picture carrying an outer shadow and a reflection.
#[must_use]
pub fn pptx_picture_effects() -> Vec<u8> {
    let pictures = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Shadowed"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="914400" y="914400"/>"#,
        r#"<a:ext cx="2743200" cy="1828800"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
        r#"<a:effectLst>"#,
        r#"<a:outerShdw blurRad="0" dist="190500" dir="2700000" algn="tl" rotWithShape="0">"#,
        r#"<a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw>"#,
        r#"<a:reflection dist="0" dir="5400000" stA="50000" endA="0" stPos="0" endPos="100000"/>"#,
        r#"</a:effectLst></p:spPr></p:pic>"#,
        r#"<p:pic><p:nvPicPr><p:cNvPr id="4" name="Glowing"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="4572000" y="914400"/>"#,
        r#"<a:ext cx="2743200" cy="1828800"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
        r#"<a:effectLst><a:glow rad="63500"><a:srgbClr val="FFFF00"/></a:glow>"#,
        r#"<a:softEdge rad="63500"/></a:effectLst></p:spPr></p:pic>"#,
    );
    pptx_picture_slide(pictures, "media/image1.png", &png(), "image/png")
}

/// A deck with one picture clipped to an ellipse and outlined.
#[must_use]
pub fn pptx_clipped_picture() -> Vec<u8> {
    let pictures = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Oval"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1371600" y="1143000"/>"#,
        r#"<a:ext cx="3657600" cy="2743200"/></a:xfrm>"#,
        r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
        r#"<a:ln w="19050"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln>"#,
        r#"</p:spPr></p:pic>"#,
    );
    pptx_picture_slide(pictures, "media/image1.png", &png(), "image/png")
}

/// A deck with one metafile picture carrying its own bitmap record.
#[must_use]
pub fn pptx_metafile_picture() -> Vec<u8> {
    let pictures = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Metafile"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1371600" y="1600200"/>"#,
        r#"<a:ext cx="2286000" cy="1143000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    pptx_picture_slide(
        pictures,
        "media/image1.emf",
        &emf_with_bitmap(),
        "image/x-emf",
    )
}

/// A deck with one GIF picture.
#[must_use]
pub fn pptx_gif_picture() -> Vec<u8> {
    let pictures = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Gif"/>"#,
        r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rId4"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1371600" y="1600200"/>"#,
        r#"<a:ext cx="3657600" cy="1828800"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    pptx_picture_slide(pictures, "media/image1.gif", &animated_gif(), "image/gif")
}

/// A Word document with a floating picture and text wrapping around it.
#[must_use]
pub fn docx_floating_picture_wrap() -> Vec<u8> {
    let picture = concat!(
        r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" "#,
        r#"simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
        r#"<wp:simplePos x="0" y="0"/>"#,
        r#"<wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH>"#,
        r#"<wp:positionV relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionV>"#,
        r#"<wp:extent cx="1828800" cy="914400"/>"#,
        r#"<wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
        r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        r#"<wp:docPr id="1" name="Picture 1" descr="A sample picture"/>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
        r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Picture 1"/><pic:cNvPicPr/></pic:nvPicPr>"#,
        r#"<pic:blipFill><a:blip r:embed="rId6"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
        r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1828800" cy="914400"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
        r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
    );
    let text = concat!(
        "This paragraph is long enough that its words wrap around the floating picture ",
        "and continue on the right side of it before the line reaches the page margin. ",
        "More words follow so the wrap covers several lines of the page, and then the ",
        "paragraph ends. A second paragraph continues below the picture once the text ",
        "has passed its bottom edge and the full column width is available again."
    );
    let body = format!(
        "{picture}<w:p><w:r><w:t>{text}</w:t></w:r></w:p><w:p><w:r><w:t>{text}</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr>"
    );
    let rels = docx_rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId6", "image", "media/image1.png"),
    ]);
    let types = docx_content_types(
        &[("png", "image/png")],
        &[("/word/styles.xml", DOCX_STYLES_TYPE)],
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/media/image1.png", &png()),
        ],
    )
}

/// A Word document whose media parts carry the wider raster formats, an animated GIF, a metafile,
/// an SVG and a format with no decoder, for the reading's delivery record.
#[must_use]
pub fn docx_with_raster_formats() -> Vec<u8> {
    let body = format!(
        "{}{}",
        r#"<w:p><w:r><w:t>Raster formats</w:t></w:r></w:p>"#, DOCX_PICTURE_PARAGRAPH,
    );
    let rels = docx_rels(&[("rId6", "image", "media/image1.png")]);
    let types = docx_content_types(&[("png", "image/png")], &[]);
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/media/image1.png", &png()),
            ("word/media/anim.gif", &animated_gif()),
            ("word/media/pic.bmp", &bmp()),
            ("word/media/scan.tiff", &tiff()),
            ("word/media/icon.ico", &ico()),
            ("word/media/vector.emf", &emf_with_bitmap()),
            ("word/media/vector.svg", &svg()),
            ("word/media/photo.heic", b"\0\0\0\x18ftypheic\0\0\0\0heic"),
        ],
    )
}

/// A Word document whose body holds one filled, outlined and rotated ellipse drawn as a
/// DrawingML shape: the document whose Word shape paint the recorded comparison checks.
#[must_use]
pub fn docx_shape_filled_outlined_rotated() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" "#,
        r#"behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1" relativeHeight="0" simplePos="0">"#,
        r#"<wp:simplePos x="0" y="0"/>"#,
        r#"<wp:positionH relativeFrom="page"><wp:posOffset>1270000</wp:posOffset></wp:positionH>"#,
        r#"<wp:positionV relativeFrom="page"><wp:posOffset>1714500</wp:posOffset></wp:positionV>"#,
        r#"<wp:extent cx="2540000" cy="1270000"/>"#,
        r#"<wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/>"#,
        r#"<wp:docPr id="1" name="Shape 1"/>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing">"#,
        r#"<wps:wsp><wps:spPr><a:xfrm rot="1800000"><a:off x="0" y="0"/>"#,
        r#"<a:ext cx="2540000" cy="1270000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
        r#"<a:solidFill><a:srgbClr val="2E74B5"><a:alpha val="75000"/></a:srgbClr></a:solidFill>"#,
        r#"<a:ln w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln>"#,
        r#"</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic>"#,
        r#"</wp:anchor></w:drawing></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    let rels = docx_rels(&[("rId1", "styles", "styles.xml")]);
    let types = docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]);
    docx_package_around(
        body,
        &docx_rich_namespaces(),
        &rels,
        &types,
        &[("word/styles.xml", DOCX_STYLES.as_bytes())],
    )
}

/// A deck whose one slide holds a filled, outlined and rotated ellipse.
#[must_use]
pub fn pptx_shape_filled_outlined_rotated() -> Vec<u8> {
    let shape = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Rotated Ellipse"/>"#,
        r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
        r#"<a:xfrm rot="1800000"><a:off x="1270000" y="1714500"/>"#,
        r#"<a:ext cx="3810000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
        r#"<a:solidFill><a:srgbClr val="2E74B5"><a:alpha val="75000"/></a:srgbClr></a:solidFill>"#,
        r#"<a:ln w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln>"#,
        r#"</p:spPr></p:sp>"#,
    );
    pptx_deck(&[PptxSlide::new(pptx_slide(shape))], "", "", &[])
}

/// A workbook whose one sheet holds a filled, outlined and rotated ellipse.
#[must_use]
pub fn xlsx_shape_filled_outlined_rotated() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Shapes" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/drawings/drawing1.xml", XLSX_DRAWING_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheetData/>"#,
        r#"<pageMargins left="1" right="1" top="1" bottom="1" header="0.5" footer="0.5"/>"#,
        r#"<pageSetup paperSize="9"/>"#,
        r#"<drawing r:id="rId1"/></worksheet>"#,
    );
    let sheet_rels = xlsx_rels(&[("rId1", "drawing", "../drawings/drawing1.xml")]);
    let drawing = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<xdr:absoluteAnchor><xdr:pos x="1270000" y="1270000"/>"#,
        r#"<xdr:ext cx="2540000" cy="1270000"/>"#,
        r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="3" name="Rotated Ellipse"/>"#,
        r#"<xdr:cNvSpPr/><xdr:nvPr/></xdr:nvSpPr><xdr:spPr>"#,
        r#"<a:xfrm rot="1800000"><a:off x="0" y="0"/><a:ext cx="2540000" cy="1270000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
        r#"<a:solidFill><a:srgbClr val="2E74B5"><a:alpha val="75000"/></a:srgbClr></a:solidFill>"#,
        r#"<a:ln w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln>"#,
        r#"</xdr:spPr></xdr:sp><xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
            ("xl/drawings/drawing1.xml", drawing.as_bytes()),
            ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ],
    )
}

/// A workbook whose one sheet holds a painted shape carrying text the workbook arm does not draw.
#[must_use]
pub fn xlsx_shape_text() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Shapes" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/drawings/drawing1.xml", XLSX_DRAWING_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheetData/>"#,
        r#"<pageMargins left="1" right="1" top="1" bottom="1" header="0.5" footer="0.5"/>"#,
        r#"<pageSetup paperSize="9"/>"#,
        r#"<drawing r:id="rId1"/></worksheet>"#,
    );
    let sheet_rels = xlsx_rels(&[("rId1", "drawing", "../drawings/drawing1.xml")]);
    let drawing = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<xdr:absoluteAnchor><xdr:pos x="1270000" y="1270000"/>"#,
        r#"<xdr:ext cx="2540000" cy="1270000"/>"#,
        r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="3" name="Text Shape"/>"#,
        r#"<xdr:cNvSpPr/><xdr:nvPr/></xdr:nvSpPr><xdr:spPr>"#,
        r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="2540000" cy="1270000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
        r#"<a:solidFill><a:srgbClr val="2E74B5"/></a:solidFill>"#,
        r#"</xdr:spPr><xdr:txBody><a:bodyPr/><a:p><a:r><a:t>Hello</a:t></a:r></a:p>"#,
        r#"</xdr:txBody></xdr:sp><xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
            ("xl/drawings/drawing1.xml", drawing.as_bytes()),
            ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ],
    )
}

/// A deck whose one slide holds a rectangle painted with a two-stop linear gradient.
#[must_use]
pub fn pptx_shape_gradient_fill() -> Vec<u8> {
    let shape = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Gradient"/>"#,
        r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
        r#"<a:xfrm><a:off x="1270000" y="1714500"/><a:ext cx="3810000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>"#,
        r#"<a:gradFill><a:gsLst>"#,
        r#"<a:gs pos="0"><a:srgbClr val="2E74B5"/></a:gs>"#,
        r#"<a:gs pos="100000"><a:srgbClr val="C00000"/></a:gs>"#,
        r#"</a:gsLst><a:lin ang="2700000" scaled="1"/></a:gradFill>"#,
        r#"<a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#,
    );
    pptx_deck(&[PptxSlide::new(pptx_slide(shape))], "", "", &[])
}

/// A deck whose one slide holds a rectangle filled with a picture.
#[must_use]
pub fn pptx_shape_picture_fill() -> Vec<u8> {
    let shape = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Picture Fill"/>"#,
        r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
        r#"<a:xfrm><a:off x="1270000" y="1714500"/><a:ext cx="3810000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
        r#"<a:blipFill><a:blip r:embed="rId4"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#,
        r#"<a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#,
    );
    let slide = PptxSlide::new(pptx_slide(shape)).with_rels(pptx_rel(
        "rId4",
        "image",
        "../media/image1.png",
    ));
    pptx_deck(
        &[slide],
        "",
        r#"<Default Extension="png" ContentType="image/png"/>"#,
        &[("ppt/media/image1.png", &png())],
    )
}

/// A deck whose one slide holds a shape drawn from a custom outline: a filled and outlined
/// triangle.
#[must_use]
pub fn pptx_shape_custom_outline() -> Vec<u8> {
    let shape = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Custom Outline"/>"#,
        r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
        r#"<a:xfrm><a:off x="1270000" y="1714500"/><a:ext cx="3810000" cy="2857500"/></a:xfrm>"#,
        r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/>"#,
        r#"<a:pathLst><a:path w="1000" h="1000">"#,
        r#"<a:moveTo><a:pt x="500" y="0"/></a:moveTo>"#,
        r#"<a:lnTo><a:pt x="1000" y="1000"/></a:lnTo>"#,
        r#"<a:lnTo><a:pt x="0" y="1000"/></a:lnTo>"#,
        r#"<a:close/></a:path></a:pathLst></a:custGeom>"#,
        r#"<a:solidFill><a:srgbClr val="2E74B5"/></a:solidFill>"#,
        r#"<a:ln w="19050"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln>"#,
        r#"</p:spPr></p:sp>"#,
    );
    pptx_deck(&[PptxSlide::new(pptx_slide(shape))], "", "", &[])
}

/// A deck whose one slide holds presets only — an ellipse, a rounded rectangle, a triangle, an
/// arrow, a chevron and a callout — so a page drawing presets reports no unshown shape.
#[must_use]
pub fn pptx_shape_presets() -> Vec<u8> {
    let mut shapes = String::new();
    for (index, preset) in [
        "ellipse",
        "roundRect",
        "triangle",
        "rightArrow",
        "chevron",
        "callout1",
    ]
    .iter()
    .enumerate()
    {
        shapes.push_str(&format!(
            concat!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{}"/>"#,
                r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
                r#"<a:xfrm><a:off x="{}" y="{}"/><a:ext cx="1270000" cy="635000"/></a:xfrm>"#,
                r#"<a:prstGeom prst="{}"><a:avLst/></a:prstGeom>"#,
                r#"<a:solidFill><a:srgbClr val="2E74B5"/></a:solidFill></p:spPr></p:sp>"#,
            ),
            index + 3,
            preset,
            254000 + (index as u32) * 1905000,
            1270000 + (index % 2) as u32 * 1905000,
            preset,
        ));
    }
    pptx_deck(&[PptxSlide::new(pptx_slide(&shapes))], "", "", &[])
}

/// A deck whose shapes each state one property the engine cannot draw: an unknown preset, a
/// pattern fill, a gradient outline, a glow and three dimensions.
#[must_use]
pub fn pptx_shape_unshown() -> Vec<u8> {
    let shape = |id: u32, name: &str, properties: &str| {
        format!(
            concat!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{}"/>"#,
                r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>"#,
                r#"<a:xfrm><a:off x="{}" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm>"#,
                r#"{}"#,
                r#"</p:spPr></p:sp>"#,
            ),
            id,
            name,
            (id - 3) * 1905000,
            properties,
        )
    };
    let mut shapes = String::new();
    shapes.push_str(&shape(
        3,
        "Unknown",
        r#"<a:prstGeom prst="notARealPreset"><a:avLst/></a:prstGeom>"#,
    ));
    shapes.push_str(&shape(
        4,
        "Pattern",
        concat!(
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:pattFill prst="pct20"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr>"#,
            r#"<a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>"#,
        ),
    ));
    shapes.push_str(&shape(
        5,
        "Outline",
        concat!(
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:ln><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs>"#,
            r#"<a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst></a:gradFill></a:ln>"#,
        ),
    ));
    shapes.push_str(&shape(
        6,
        "Glow",
        concat!(
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#,
            r#"<a:effectLst><a:glow rad="63500"><a:srgbClr val="FF0000"/></a:glow></a:effectLst>"#,
        ),
    ));
    shapes.push_str(&shape(
        7,
        "Depth",
        concat!(
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="0000FF"/></a:solidFill>"#,
            r#"<a:sp3d><a:extrusionH val="63500"/></a:sp3d>"#,
        ),
    ));
    pptx_deck(&[PptxSlide::new(pptx_slide(&shapes))], "", "", &[])
}

/// The `a:tbl` a slide draws: two rows of two cells, each cell's text a paragraph.
fn pptx_table(id: u32, name: &str, rows: [[&str; 2]; 2]) -> String {
    let mut cells = String::new();
    for row in rows {
        cells.push_str(&format!(r#"<a:tr h="{PPTX_ROW_HEIGHT}">"#));
        for cell in row {
            cells.push_str(concat!(
                "<a:tc><a:txBody><a:bodyPr/><a:p><a:r>",
                r#"<a:rPr lang="en-US"/>"#,
                "<a:t>",
            ));
            cells.push_str(cell);
            cells.push_str("</a:t></a:r></a:p></a:txBody></a:tc>");
        }
        cells.push_str("</a:tr>");
    }
    pptx_table_frame(id, name, 2, &cells)
}

/// The `a:tbl` of the `rich.pptx` deck: the same two rows of two cells, with the first row's two
/// cells merged into one. DrawingML keeps the absorbed cell as an `a:tc` of its own — `hMerge="1"`,
/// with a text body holding one empty paragraph — and the cell it starts in states the span.
fn pptx_merged_table() -> String {
    let cell = |text: &str| {
        format!(
            concat!(
                "<a:tc><a:txBody><a:bodyPr/><a:p><a:r>",
                r#"<a:rPr lang="en-US"/>"#,
                "<a:t>{}</a:t></a:r></a:p></a:txBody></a:tc>",
            ),
            escape(text)
        )
    };
    let cells = format!(
        concat!(
            r#"<a:tr h="{}"><a:tc gridSpan="2"><a:txBody><a:bodyPr/><a:p><a:r>"#,
            r#"<a:rPr lang="en-US"/><a:t>A1</a:t></a:r></a:p></a:txBody></a:tc>"#,
            r#"<a:tc hMerge="1"><a:txBody><a:bodyPr/>"#,
            r#"<a:p><a:endParaRPr lang="en-US"/></a:p></a:txBody></a:tc></a:tr>"#,
            r#"<a:tr h="{}">{}{}</a:tr>"#,
        ),
        PPTX_ROW_HEIGHT,
        PPTX_ROW_HEIGHT,
        cell("A2"),
        cell("B2"),
    );
    pptx_table_frame(10, "Table", 2, &cells)
}

/// The `p:graphicFrame` a slide draws a 2×2 table in, `rows` being its `a:tr` elements.
fn pptx_table_frame(id: u32, name: &str, columns: usize, rows: &str) -> String {
    let grid = r#"<a:gridCol w="2000000"/>"#.repeat(columns);
    format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{}" name="{}"/>"#,
            r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="0" y="0"/><a:ext cx="4000000" cy="2000000"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">"#,
            "<a:tbl><a:tblGrid>{}</a:tblGrid>{}",
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        ),
        id,
        escape(name),
        grid,
        rows,
    )
}

/// The `p:graphicFrame` a slide draws `id`'s chart in.
fn pptx_chart_frame(id: &str) -> String {
    format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="11" name="Chart"/>"#,
            r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="0" y="0"/><a:ext cx="4000000" cy="2000000"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
            r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{}"/>"#,
            r#"</a:graphicData></a:graphic></p:graphicFrame>"#,
        ),
        id,
    )
}

/// The `p:graphicFrame` a slide draws `id`'s diagram in.
fn pptx_diagram_frame(id: &str) -> String {
    format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="12" name="Diagram"/>"#,
            r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="0" y="0"/><a:ext cx="4000000" cy="2000000"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram">"#,
            r#"<dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="{}"/>"#,
            r#"</a:graphicData></a:graphic></p:graphicFrame>"#,
        ),
        id,
    )
}

/// A deck with a table and a chart, a hidden slide, legacy comments with and without an author, a
/// threaded comment and speaker notes.
#[must_use]
pub fn pptx_rich() -> Vec<u8> {
    let first = PptxSlide::new(pptx_slide(&format!(
        "{}{}{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "First slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
        pptx_merged_table(),
        pptx_chart_frame("rId3"),
    )))
    .with_rels(pptx_rel("rId3", "chart", "../charts/chart1.xml"))
    .with_notes("A speaker note");
    let second = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    )))
    .with_rels(pptx_rel("rId3", "comments", "../comments/comment1.xml"));
    let third = PptxSlide::new(format!(
        r#"<p:sld {PPTX_NAMESPACES} show="0"><p:cSld><p:spTree>{PPTX_EMPTY_TREE}{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Third slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Gamma body"),
    ))
    .with_rels(pptx_rel(
        "rId3",
        "http://schemas.microsoft.com/office/2018/10/relationships/comments",
        "../comments/modernComment_1.xml",
    ));
    let presentation_extra = concat!(
        r#"<Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors" Target="commentAuthors.xml"/>"#,
        r#"<Relationship Id="rId8" Type="http://schemas.microsoft.com/office/2018/10/relationships/authors" Target="authors.xml"/>"#,
    );
    let content_extra = format!(
        concat!(
            r#"<Override PartName="/ppt/charts/chart1.xml" ContentType="{chart}"/>"#,
            r#"<Override PartName="/ppt/commentAuthors.xml" ContentType="{authors}"/>"#,
            r#"<Override PartName="/ppt/authors.xml" ContentType="{modern}"/>"#,
            r#"<Override PartName="/ppt/comments/comment1.xml" ContentType="{legacy}"/>"#,
            r#"<Override PartName="/ppt/comments/modernComment_1.xml" ContentType="{modern_comments}"/>"#,
        ),
        chart = PPTX_CHART_TYPE,
        authors = PPTX_COMMENT_AUTHORS_TYPE,
        modern = PPTX_MODERN_AUTHORS_TYPE,
        legacy = PPTX_LEGACY_COMMENTS_TYPE,
        modern_comments = PPTX_MODERN_COMMENTS_TYPE,
    );
    let authors = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:cmAuthorLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cmAuthor id="0" name="Anna Petrova" initials="AP"/>"#,
        r#"</p:cmAuthorLst>"#,
    );
    let modern_authors = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p188:authorLst xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main">"#,
        r#"<p188:author id="{5C4A1C0A-0000-0000-0000-000000000002}" name="Ivan Petrov" initials="IP"/>"#,
        r#"</p188:authorLst>"#,
    );
    let legacy_comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cm authorId="0" idx="1"><p:pos x="1" y="2"/><p:text>needs a citation</p:text></p:cm>"#,
        r#"<p:cm authorId="7" idx="2"><p:text>agreed</p:text></p:cm>"#,
        r#"</p:cmLst>"#,
    );
    let modern_comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p188:cmLst xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<p188:cm authorId="{5C4A1C0A-0000-0000-0000-000000000002}" idx="1">"#,
        r#"<p188:txBody><a:p><a:r><a:t>Needs a citation</a:t></a:r></a:p></p188:txBody>"#,
        r#"</p188:cm></p188:cmLst>"#,
    );
    let chart = docx_chart_part();
    pptx_deck(
        &[first, second, third],
        presentation_extra,
        &content_extra,
        &[
            ("ppt/charts/chart1.xml", &chart),
            ("ppt/commentAuthors.xml", authors.as_bytes()),
            ("ppt/authors.xml", modern_authors.as_bytes()),
            ("ppt/comments/comment1.xml", legacy_comments.as_bytes()),
            (
                "ppt/comments/modernComment_1.xml",
                modern_comments.as_bytes(),
            ),
        ],
    )
}

/// A deck with a diagram whose data is read and one whose data is not, a slide with no text, and
/// a media part of every kind the deck reading reports.
#[must_use]
pub fn pptx_with_diagram_and_media() -> Vec<u8> {
    let first = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Diagram"),
        pptx_diagram_frame("rId3"),
    )))
    .with_rels(pptx_rel("rId3", "diagramData", "../diagrams/data1.xml"));
    let second = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Lost diagram"),
        pptx_diagram_frame("rId3"),
    )))
    .with_rels(pptx_rel("rId3", "diagramData", "../diagrams/data2.xml"));
    let third = PptxSlide::new(format!(
        r#"<p:sld {PPTX_NAMESPACES}><p:cSld><p:spTree>{PPTX_EMPTY_TREE}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
    ));
    let diagram = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<dgm:ptLst><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>North</a:t></a:r></a:p></dgm:t></dgm:pt>"#,
        r#"<dgm:pt type="node"><dgm:t><a:p><a:r><a:t>South</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst>"#,
        r#"</dgm:dataModel>"#,
    );
    pptx_deck(
        &[first, second, third],
        "",
        r#"<Override PartName="/ppt/diagrams/data1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml"/>"#,
        &[
            ("ppt/diagrams/data1.xml", diagram.as_bytes()),
            ("ppt/media/photo.png", &png()),
            (
                "ppt/media/video1.mp4",
                b"video bytes this reading never shows",
            ),
            (
                "ppt/media/sound.m4a",
                b"audio bytes this reading never shows",
            ),
            (
                "ppt/media/payload.bin",
                b"media of no kind this reading names",
            ),
            (
                "ppt/media/vector.emf",
                b"EMF bytes this stack cannot decode",
            ),
            ("ppt/embeddings/oleObject1.bin", b"OLE bytes"),
        ],
    )
}

/// A deck with eight distinct pictures, more than the caller's attachment cap.
#[must_use]
pub fn pptx_with_many_pictures() -> Vec<u8> {
    let slide = PptxSlide::new(pptx_slide(&pptx_text_shape(
        2,
        "Title",
        r#"<p:ph type="title"/>"#,
        "Eight pictures",
    )));
    let picture = png();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 1..=8 {
        parts.push((format!("ppt/media/image{index}.png"), picture.clone()));
    }
    let refs: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    pptx_deck(&[slide], "", "", &refs)
}

// ── pptx decks ──────────────────────────────────────────────────────────────────────────────

/// The slide and notes sizes the generated decks state: the size a created deck gets when the request
/// names none (`rules.pptx_default_size`), and the 4:3 notes page.
const PPTX_SIZES: &str =
    r#"<p:sldSz cx="9144000" cy="5143500"/><p:notesSz cx="6858000" cy="9144000"/>"#;
/// The notes size alone, for a presentation that states no slide size of its own.
const PPTX_NOTES_SIZE: &str = r#"<p:notesSz cx="6858000" cy="9144000"/>"#;
/// The relationships of a slide that names no layout: a part declaring none at all.
const PPTX_NO_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#,
);
/// The content type of a deck's own presentation part.
const PPTX_PRESENTATION_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
/// The content type of a slide layout.
const PPTX_LAYOUT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
/// The content type of a slide master.
const PPTX_MASTER_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml";
/// The content type of a notes master.
const PPTX_NOTES_MASTER_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
/// The content type of a theme.
const PPTX_THEME_TYPE: &str = "application/vnd.openxmlformats-officedocument.theme+xml";

/// A relationships part from the `(id, kind, target)` entries given, in the order a reader sees
/// them: `kind` is a relationship kind under the officeDocument namespace, or a full type URL when
/// it names a namespace of its own (see [`pptx_rel`]).
fn pptx_rels_of(entries: &[(&str, &str, &str)]) -> String {
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    ));
    for (id, kind, target) in entries {
        rels.push_str(&pptx_rel(id, kind, target));
    }
    rels.push_str("</Relationships>");
    rels
}

/// The `.rels` part that belongs to `part`, by the OPC convention every family follows.
fn pptx_rels_part(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((directory, name)) => format!("{directory}/_rels/{name}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// One slide's two parts: its own, under `part`, and the relationships it declares.
fn pptx_slide_parts(part: &str, xml: &str, rels: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (part.to_owned(), xml.as_bytes().to_vec()),
        (pptx_rels_part(part), rels.as_bytes().to_vec()),
    ]
}

/// A deck's `[Content_Types].xml`: the two defaults every package states, then the presentation's
/// own type and `slide` for each of `slide_parts`, then `extra` — one `(part, content type)` pair
/// each. `layout` and `notes_master` say whether the deck holds those parts.
fn pptx_deck_types(
    presentation: &str,
    slide: &str,
    slide_parts: &[&str],
    layout: bool,
    notes_master: bool,
    extra: &[(&str, &str)],
) -> String {
    let mut overrides: Vec<(&str, &str)> = vec![("ppt/presentation.xml", presentation)];
    if layout {
        overrides.push(("ppt/slideLayouts/slideLayout1.xml", PPTX_LAYOUT_TYPE));
    }
    overrides.push(("ppt/slideMasters/slideMaster1.xml", PPTX_MASTER_TYPE));
    if notes_master {
        overrides.push(("ppt/notesMasters/notesMaster1.xml", PPTX_NOTES_MASTER_TYPE));
    }
    overrides.push(("ppt/theme/theme1.xml", PPTX_THEME_TYPE));
    for part in slide_parts {
        overrides.push((part, slide));
    }
    overrides.extend_from_slice(extra);
    let mut types = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    ));
    for (part, content_type) in overrides {
        types.push_str(&format!(
            r#"<Override PartName="/{part}" ContentType="{content_type}"/>"#
        ));
    }
    types.push_str("</Types>");
    types
}

/// The parts a deck's shell holds whatever its slides: the package's own relationships, the
/// master, the theme and — when `layout` — the layout the master draws through, each with the
/// relationships it declares.
fn pptx_shell_parts(layout: bool) -> Vec<(String, Vec<u8>)> {
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#,
        r#"</Relationships>"#,
    );
    let mut master_rels = vec![("rId2", "theme", "../theme/theme1.xml")];
    if layout {
        master_rels.insert(
            0,
            ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
        );
    }
    let mut parts: Vec<(String, Vec<u8>)> = vec![
        ("_rels/.rels".to_owned(), root_rels.as_bytes().to_vec()),
        (
            "ppt/slideMasters/slideMaster1.xml".to_owned(),
            PPTX_MASTER.as_bytes().to_vec(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_owned(),
            pptx_rels_of(&master_rels).into_bytes(),
        ),
        (
            "ppt/theme/theme1.xml".to_owned(),
            PPTX_THEME.as_bytes().to_vec(),
        ),
    ];
    if layout {
        parts.push((
            "ppt/slideLayouts/slideLayout1.xml".to_owned(),
            PPTX_LAYOUT.as_bytes().to_vec(),
        ));
        parts.push((
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_owned(),
            pptx_rels_of(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])
                .into_bytes(),
        ));
    }
    parts
}

/// The notes master a deck needs before a notes slide can be created for one of its slides, and the
/// theme it draws through.
fn pptx_notes_master_parts() -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "ppt/notesMasters/notesMaster1.xml".to_owned(),
            PPTX_NOTES_MASTER.as_bytes().to_vec(),
        ),
        (
            "ppt/notesMasters/_rels/notesMaster1.xml.rels".to_owned(),
            pptx_rels_of(&[("rId1", "theme", "../theme/theme1.xml")]).into_bytes(),
        ),
    ]
}

/// The presentation part around `slide_ids`, with the notes-master list `notes_master` names a
/// relationship for and `body` — whatever the deck states after its slide list, its `<p:sldSz>`
/// among it.
fn pptx_presentation_of(slide_ids: &str, notes_master: Option<&str>, body: &str) -> String {
    let notes = notes_master.map_or_else(String::new, |id| {
        format!(r#"<p:notesMasterIdLst><p:notesMasterId r:id="{id}"/></p:notesMasterIdLst>"#)
    });
    format!(
        concat!(
            "{}<p:presentation {}>",
            "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>",
            "{}<p:sldIdLst>{}</p:sldIdLst>{}",
            "</p:presentation>",
        ),
        DECLARATION, PPTX_NAMESPACES, notes, slide_ids, body,
    )
}

/// A presentation part's relationships: the master, the theme, the notes master when the deck has
/// one, then one entry per slide part in the order the slide list names them — `rId3` upwards, so
/// the notes master's `rId6` is left to it and a deck of four or more slides states none.
fn pptx_presentation_rels_of(slides: &[&str], notes_master: bool) -> String {
    let mut entries: Vec<(String, &str, String)> = vec![
        (
            "rId1".to_owned(),
            "slideMaster",
            "slideMasters/slideMaster1.xml".to_owned(),
        ),
        ("rId2".to_owned(), "theme", "theme/theme1.xml".to_owned()),
    ];
    if notes_master {
        entries.push((
            "rId6".to_owned(),
            "notesMaster",
            "notesMasters/notesMaster1.xml".to_owned(),
        ));
    }
    for (index, part) in slides.iter().enumerate() {
        entries.push((format!("rId{}", index + 3), "slide", (*part).to_owned()));
    }
    let borrowed: Vec<(&str, &str, &str)> = entries
        .iter()
        .map(|(id, kind, target)| (id.as_str(), *kind, target.as_str()))
        .collect();
    pptx_rels_of(&borrowed)
}

/// The package around `parts`, in the order given, with `content_types` first when the package has
/// a `[Content_Types].xml` at all.
fn pptx_package_of(content_types: Option<&str>, parts: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let mut owned: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(types) = content_types {
        owned.push(("[Content_Types].xml".to_owned(), types.as_bytes().to_vec()));
    }
    owned.extend(parts);
    let entries: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    package(&entries)
}

/// The `p:pic` a slide draws the media part its relationship `rel` names in.
fn pptx_picture(id: u32, rel: &str) -> String {
    format!(
        concat!(
            r#"<p:pic><p:nvPicPr><p:cNvPr id="{}" name="Picture"/>"#,
            r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
            r#"<p:blipFill><a:blip r:embed="{}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
            r#"<p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000000" cy="500000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        ),
        id, rel,
    )
}

/// The `a:tbl` of the `table.pptx` deck: two rows of two cells, the last holding two paragraphs so
/// a paragraph inside a cell can be addressed without emptying the cell.
fn pptx_table_with_two_paragraphs() -> String {
    fn cell(paragraphs: &[&str]) -> String {
        let mut body = String::new();
        for text in paragraphs {
            body.push_str(&format!(
                r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r></a:p>"#,
                escape(text)
            ));
        }
        format!("<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{body}</a:txBody><a:tcPr/></a:tc>")
    }
    format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="10" name="Table"/>"#,
            r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="0" y="0"/><a:ext cx="4000000" cy="2000000"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">"#,
            r#"<a:tbl><a:tblGrid><a:gridCol w="2000000"/><a:gridCol w="2000000"/></a:tblGrid>"#,
            r#"<a:tr h="{}">{}{}</a:tr><a:tr h="{}">{}{}</a:tr>"#,
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        ),
        PPTX_ROW_HEIGHT,
        cell(&["Cell B"]),
        cell(&["Cell C"]),
        PPTX_ROW_HEIGHT,
        cell(&["Cell D"]),
        cell(&["Cell A", "Cell A2"]),
    )
}

/// A deck whose presentation states no `<p:sldSz>`, so every placement is read against the
/// 10in × 7½in size a presentation without one is read at.
#[must_use]
pub fn pptx_no_size() -> Vec<u8> {
    let slides = pptx_titled_slides(&["No size", "Second slide"]);
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        Some("rId6"),
        PPTX_NOTES_SIZE,
    );
    let presentation_rels =
        pptx_presentation_rels_of(&["slides/slide1.xml", "slides/slide2.xml"], true);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
        true,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// A deck whose slides name no layout and whose package holds none, so a new slide has nothing to
/// be built on.
#[must_use]
pub fn pptx_no_layout() -> Vec<u8> {
    let slides = pptx_titled_slides(&["No layout", "Second slide"]);
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        Some("rId6"),
        PPTX_SIZES,
    );
    let presentation_rels =
        pptx_presentation_rels_of(&["slides/slide1.xml", "slides/slide2.xml"], true);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
        false,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(false);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, PPTX_NO_RELS);
    pptx_package_of(Some(&types), parts)
}

/// A deck holding no notes master and naming none, so no notes slide can be created for a slide
/// that has no notes.
#[must_use]
pub fn pptx_no_notes_master() -> Vec<u8> {
    let slides = pptx_titled_slides(&["No notes master", "Second slide"]);
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        None,
        PPTX_SIZES,
    );
    let presentation_rels =
        pptx_presentation_rels_of(&["slides/slide1.xml", "slides/slide2.xml"], false);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
        true,
        false,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// Two slides beside two notes masters, the presentation declaring the second: a notes slide
/// created for a slide that has none is wired to the declared master, not the first the package
/// holds.
#[must_use]
pub fn pptx_two_notes_masters() -> Vec<u8> {
    let slides = pptx_titled_slides(&["First slide", "Second slide"]);
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        Some("rId7"),
        PPTX_SIZES,
    );
    let presentation_rels = pptx_rels_of(&[
        ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
        ("rId2", "theme", "theme/theme1.xml"),
        ("rId3", "slide", "slides/slide1.xml"),
        ("rId4", "slide", "slides/slide2.xml"),
        ("rId6", "notesMaster", "notesMasters/notesMaster1.xml"),
        ("rId7", "notesMaster", "notesMasters/notesMaster2.xml"),
    ]);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
        true,
        true,
        &[("ppt/notesMasters/notesMaster2.xml", PPTX_NOTES_MASTER_TYPE)],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    parts.extend(pptx_notes_master_parts());
    parts.push((
        "ppt/notesMasters/notesMaster2.xml".to_owned(),
        PPTX_NOTES_MASTER.as_bytes().to_vec(),
    ));
    parts.push((
        "ppt/notesMasters/_rels/notesMaster2.xml.rels".to_owned(),
        pptx_rels_of(&[("rId1", "theme", "../theme/theme1.xml")]).into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// One slide whose own relationships declare speaker notes the package does not hold: the deck's
/// only slide, so it is also the one a deletion is refused.
#[must_use]
pub fn pptx_missing_notes() -> Vec<u8> {
    let slide = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Only slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
    )))
    .with_rels(pptx_rel(
        "rId2",
        "notesSlide",
        "../notesSlides/notesSlide1.xml",
    ));
    pptx_deck(&[slide], "", "", &[])
}

/// The basic two-slide deck without its `[Content_Types].xml`, which no edit of this family can
/// name a part without.
#[must_use]
pub fn pptx_no_content_types() -> Vec<u8> {
    let slides = pptx_titled_slides(&["No content types", "Second slide"]);
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        Some("rId6"),
        PPTX_SIZES,
    );
    let presentation_rels =
        pptx_presentation_rels_of(&["slides/slide1.xml", "slides/slide2.xml"], true);
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(None, parts)
}

/// Four slides whose `<p:sldIdLst>` holds three entries and whose fourth `<p:sldId>` sits outside
/// it: a reading numbers four slides while the list numbers three.
#[must_use]
pub fn pptx_list_disagrees() -> Vec<u8> {
    let slides =
        pptx_titled_slides(&["First slide", "Second slide", "Third slide", "Fourth slide"]);
    let presentation = pptx_presentation_of(
        concat!(
            r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
            r#"<p:sldId id="258" r:id="rId5"/>"#,
        ),
        None,
        concat!(
            r#"<p:sldId id="259" r:id="rId6"/>"#,
            r#"<p:sldSz cx="9144000" cy="5143500"/><p:notesSz cx="6858000" cy="9144000"/>"#,
        ),
    );
    let presentation_rels = pptx_presentation_rels_of(
        &[
            "slides/slide1.xml",
            "slides/slide2.xml",
            "slides/slide3.xml",
            "slides/slide4.xml",
        ],
        false,
    );
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &[
            "ppt/slides/slide1.xml",
            "ppt/slides/slide2.xml",
            "ppt/slides/slide3.xml",
            "ppt/slides/slide4.xml",
        ],
        true,
        false,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// Three slides whose slide list names them in another order than their file names do: a list the
/// reading and the writer both number by, so a move or a copy has a position to take.
#[must_use]
pub fn pptx_list_reordered() -> Vec<u8> {
    let slides = pptx_titled_slides(&["First slide", "Second slide", "Third slide"]);
    let presentation = pptx_presentation_of(
        concat!(
            r#"<p:sldId id="256" r:id="rId5"/><p:sldId id="257" r:id="rId3"/>"#,
            r#"<p:sldId id="258" r:id="rId4"/>"#,
        ),
        Some("rId6"),
        PPTX_SIZES,
    );
    let presentation_rels = pptx_presentation_rels_of(
        &[
            "slides/slide1.xml",
            "slides/slide2.xml",
            "slides/slide3.xml",
        ],
        true,
    );
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &[
            "ppt/slides/slide1.xml",
            "ppt/slides/slide2.xml",
            "ppt/slides/slide3.xml",
        ],
        true,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// Three slides whose presentation carries a custom show and a section list, neither of which any
/// edit changes.
#[must_use]
pub fn pptx_sections() -> Vec<u8> {
    let slides = pptx_titled_slides(&["First slide", "Second slide", "Third slide"]);
    // The section list is a `p14` extension, so the root declares the namespace the element
    // carries rather than leaving it to a prefix the part never binds.
    let presentation = format!(
        concat!(
            "{}<p:presentation {} ",
            r#"xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main">"#,
            "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>",
            "<p:notesMasterIdLst><p:notesMasterId r:id=\"rId6\"/></p:notesMasterIdLst>",
            "<p:sldIdLst>{}</p:sldIdLst>",
            "{}",
            r#"<p:custShowLst><p:custShow name="Show 1" id="0">"#,
            r#"<p:sldLst><p:sld r:id="rId3"/></p:sldLst></p:custShow></p:custShowLst>"#,
            "<p:extLst><p:ext uri=\"{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}\">",
            "<p14:sectionLst>",
            r#"<p14:section name="Section One" id="{{6A1B2C3D-0000-0000-0000-000000000001}}">"#,
            r#"<p14:sldIdLst><p14:sldId id="256"/><p14:sldId id="257"/></p14:sldIdLst>"#,
            "</p14:section></p14:sectionLst></p:ext></p:extLst>",
            "</p:presentation>",
        ),
        DECLARATION,
        PPTX_NAMESPACES,
        concat!(
            r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
            r#"<p:sldId id="258" r:id="rId5"/>"#,
        ),
        PPTX_SIZES,
    );
    let presentation_rels = pptx_presentation_rels_of(
        &[
            "slides/slide1.xml",
            "slides/slide2.xml",
            "slides/slide3.xml",
        ],
        true,
    );
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &[
            "ppt/slides/slide1.xml",
            "ppt/slides/slide2.xml",
            "ppt/slides/slide3.xml",
        ],
        true,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// A macro-enabled deck: its presentation and slides carry the macro-enabled content types, and a
/// `vbaProject.bin` part is declared beside the presentation's relationship to it.
#[must_use]
pub fn pptx_macro() -> Vec<u8> {
    let slides = pptx_titled_slides(&["First slide", "Second slide"]);
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        Some("rId6"),
        PPTX_SIZES,
    );
    // The macros the package holds: the one relationship a macro-enabled deck states past its
    // slides, under the namespace Microsoft keeps its own relationships in.
    let presentation_rels = pptx_rels_of(&[
        ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
        ("rId2", "theme", "theme/theme1.xml"),
        ("rId6", "notesMaster", "notesMasters/notesMaster1.xml"),
        ("rId3", "slide", "slides/slide1.xml"),
        ("rId4", "slide", "slides/slide2.xml"),
        (
            "rId7",
            "http://schemas.microsoft.com/office/2006/relationships/vbaProject",
            "vbaProject.bin",
        ),
    ]);
    let types = pptx_deck_types(
        "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml",
        "application/vnd.ms-powerpoint.slide.macroEnabled+xml",
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
        true,
        true,
        &[("ppt/vbaProject.bin", "application/vnd.ms-office.vbaProject")],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    parts.push((
        "ppt/vbaProject.bin".to_owned(),
        b"the project a macro-enabled deck holds".to_vec(),
    ));
    pptx_package_of(Some(&types), parts)
}

/// Two slides and the signature part a signed package carries, which an edit changes the meaning
/// of without being able to change the signature.
#[must_use]
pub fn pptx_signed() -> Vec<u8> {
    // The first slide's body holds a run that is already bold: a format request that states bold
    // again writes the bytes the run already has, so a call can succeed without changing the file —
    // which is what proves the signature note is raised only for a change.
    let first = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "First slide"),
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/>"#,
            r#"<p:txBody><a:bodyPr/><a:lstStyle/>"#,
            r#"<a:p><a:r><a:rPr lang="en-US" b="1"/><a:t>Alpha</a:t></a:r>"#,
            r#"<a:r><a:rPr lang="en-US"/><a:t> body</a:t></a:r></a:p>"#,
            r#"</p:txBody></p:sp>"#,
        ),
    )));
    let second = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    )));
    let slides = [first, second];
    let signature = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo/></Signature>"#,
    );
    pptx_deck(
        &slides,
        "",
        concat!(
            r#"<Override PartName="/_xmlsignatures/sig1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml"/>"#,
        ),
        &[("_xmlsignatures/sig1.xml", signature.as_bytes())],
    )
}

/// Three slides whose first carries a chart, a picture, a comment thread and a diagram — the parts
/// a slide's deletion leaves behind and a copy shares — and speaker notes.
#[must_use]
pub fn pptx_assets() -> Vec<u8> {
    let first = PptxSlide::new(pptx_slide(&format!(
        "{}{}{}{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Assets"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
        pptx_chart_frame("rId3"),
        pptx_picture(20, "rId4"),
        pptx_diagram_frame("rId6"),
    )))
    .with_rels(format!(
        "{}{}{}{}",
        pptx_rel("rId3", "chart", "../charts/chart1.xml"),
        pptx_rel("rId4", "image", "../media/image1.png"),
        pptx_rel("rId5", "comments", "../comments/comment1.xml"),
        pptx_rel("rId6", "diagramData", "../diagrams/data1.xml"),
    ))
    .with_notes("First slide notes");
    let second = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    )));
    let third = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Third slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Gamma body"),
    )));
    let chart = docx_chart_part();
    let comments = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cm authorId="0" idx="1"><p:pos x="1" y="2"/><p:text>Comment on the first slide</p:text></p:cm>"#,
        r#"</p:cmLst>"#,
    );
    let diagram = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<dgm:ptLst><dgm:pt type="node"><dgm:t><a:p><a:r><a:t>Chart flow</a:t></a:r></a:p></dgm:t></dgm:pt>"#,
        r#"</dgm:ptLst></dgm:dataModel>"#,
    );
    let picture = png();
    let content_extra = format!(
        concat!(
            r#"<Override PartName="/ppt/charts/chart1.xml" ContentType="{chart}"/>"#,
            r#"<Override PartName="/ppt/comments/comment1.xml" ContentType="{comments}"/>"#,
            r#"<Override PartName="/ppt/diagrams/data1.xml" ContentType="{diagram}"/>"#,
            r#"<Override PartName="/ppt/media/image1.png" ContentType="image/png"/>"#,
        ),
        chart = PPTX_CHART_TYPE,
        comments = PPTX_LEGACY_COMMENTS_TYPE,
        diagram = "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml",
    );
    pptx_deck(
        &[first, second, third],
        "",
        &content_extra,
        &[
            ("ppt/charts/chart1.xml", &chart),
            ("ppt/comments/comment1.xml", comments.as_bytes()),
            ("ppt/diagrams/data1.xml", diagram.as_bytes()),
            ("ppt/media/image1.png", &picture),
        ],
    )
}

/// Two slides whose first body holds a paragraph of three differently formatted runs beside one
/// paragraph of a single run.
#[must_use]
pub fn pptx_runs() -> Vec<u8> {
    let first = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Runs"),
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>"#,
            r#"<a:p><a:r><a:rPr b="1"/><a:t>Alpha</a:t></a:r>"#,
            r#"<a:r><a:rPr i="1"/><a:t>Beta</a:t></a:r>"#,
            r#"<a:r><a:t>Gamma</a:t></a:r></a:p>"#,
            r#"<a:p><a:r><a:t>Tail</a:t></a:r></a:p>"#,
            r#"</p:txBody></p:sp>"#,
        ),
    ));
    let second = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    ));
    pptx_deck(
        &[PptxSlide::new(first), PptxSlide::new(second)],
        "",
        "",
        &[],
    )
}

/// One slide whose body holds a paragraph of a single run beside a paragraph whose run holds
/// another: a part DrawingML does not produce, and the one a rewrite's second range can start past
/// what its first left. The outer run's fill is long, so formatting it shortens the part.
///
/// No recorded comparison case can carry this deck: the part a rewrite of it produces has an unclosed `<a:p>`,
/// which no package model can read. The test that witnesses the operation's bytes instead is
/// `writing::pptx`'s `a_part_whose_runs_nest_is_formatted_where_pptxgenjs_formats_it`.
#[must_use]
pub fn pptx_nested_runs() -> Vec<u8> {
    let slide = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Deck"),
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>"#,
            r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>Plain</a:t></a:r></a:p>"#,
            r#"<a:p><a:r><a:r><a:rPr lang="en-US"><a:solidFill>"#,
            r#"<a:schemeClr val="accent1"><a:lumMod val="75000"/><a:lumOff val="25000"/></a:schemeClr>"#,
            r#"</a:solidFill></a:rPr><a:t>Nested</a:t></a:r></a:r></a:p>"#,
            r#"</p:txBody></p:sp>"#,
        ),
    ));
    pptx_deck(&[PptxSlide::new(slide)], "", "", &[])
}

/// Two slides whose first holds a title, a body of one paragraph and a table whose last cell holds
/// two paragraphs.
#[must_use]
pub fn pptx_table_deck() -> Vec<u8> {
    let first = pptx_slide(&format!(
        "{}{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Table slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Body line"),
        pptx_table_with_two_paragraphs(),
    ));
    let second = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    ));
    pptx_deck(
        &[PptxSlide::new(first), PptxSlide::new(second)],
        "",
        "",
        &[],
    )
}

/// Two slides whose first holds two tables in a row: each is a table block of its own in the
/// reading, and a cell of the second is addressable by its table number.
#[must_use]
pub fn pptx_two_tables_deck() -> Vec<u8> {
    let first = pptx_slide(&format!(
        "{}{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Two tables"),
        pptx_table(10, "First table", [["A1", "B1"], ["A2", "B2"]]),
        pptx_table(11, "Second table", [["C1", "D1"], ["C2", "D2"]]),
    ));
    let second = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    ));
    pptx_deck(
        &[PptxSlide::new(first), PptxSlide::new(second)],
        "",
        "",
        &[],
    )
}

/// One slide whose table states more columns than the vocabulary's `pptx_table_columns_max`: the
/// reading keeps the columns it reads and names the ones it left out. Its first and last cells state
/// text, so the columns the reading keeps and the ones it drops are told apart.
#[must_use]
pub fn pptx_wide_table_deck() -> Vec<u8> {
    let stated = crate::vocabulary::vocabulary()
        .engine
        .pptx_table_columns_max
        + 2;
    let mut cells = String::new();
    for column in 0..stated {
        let text = match column {
            0 => "First",
            column if column + 1 == stated => "Last",
            _ => "",
        };
        cells.push_str(&format!(
            concat!(
                "<a:tc><a:txBody><a:bodyPr/><a:p><a:r>",
                r#"<a:rPr lang="en-US"/>"#,
                "<a:t>{}</a:t></a:r></a:p></a:txBody></a:tc>",
            ),
            text
        ));
    }
    let rows = format!(r#"<a:tr h="{PPTX_ROW_HEIGHT}">{cells}</a:tr>"#);
    let slide = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Wide table"),
        pptx_table_frame(10, "Wide table", stated, &rows),
    ));
    pptx_deck(&[PptxSlide::new(slide)], "", "", &[])
}

/// Two slides with a title and a body each, the shape a picture or a table placed past the slide's
/// edge is added to.
#[must_use]
pub fn pptx_boxes() -> Vec<u8> {
    let slides = ["First slide", "Second slide"].map(|title| {
        PptxSlide::new(pptx_slide(&format!(
            "{}{}",
            pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, title),
            pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
        )))
    });
    pptx_deck(&slides, "", "", &[])
}

/// Three slides: one whose `<p:cSld>` holds no shape tree, one whose shape tree holds only a table,
/// and one a reading and an edit both read.
#[must_use]
pub fn pptx_no_shape_tree() -> Vec<u8> {
    let bare = format!(
        "{DECLARATION}<p:sld {PPTX_NAMESPACES}><p:cSld/><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
    );
    let table_only = format!(
        "{DECLARATION}<p:sld {PPTX_NAMESPACES}><p:cSld><p:spTree>{PPTX_EMPTY_TREE}{}</p:spTree></p:cSld>\
         <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
        pptx_table(10, "Table", [["A1", "B1"], ["A2", "B2"]]),
    );
    let normal = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Third slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Gamma body"),
    ));
    pptx_deck(
        &[
            PptxSlide::new(bare),
            PptxSlide::new(table_only),
            PptxSlide::new(normal),
        ],
        "",
        "",
        &[],
    )
}

/// Two slides whose first declares and holds notes whose only shape is the slide image, so the
/// notes have no body for a paragraph to go in.
#[must_use]
pub fn pptx_notes_no_body() -> Vec<u8> {
    let first = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "First slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
    )))
    .with_rels(pptx_rel(
        "rId2",
        "notesSlide",
        "../notesSlides/notesSlide1.xml",
    ));
    let second = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    )));
    let notes = format!(
        concat!(
            "{}<p:notes {}><p:cSld><p:spTree>{}",
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>"#,
            "</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
        ),
        DECLARATION, PPTX_NAMESPACES, PPTX_EMPTY_TREE,
    );
    let notes_rels = pptx_rels_of(&[
        ("rId1", "slide", "../slides/slide1.xml"),
        ("rId2", "notesMaster", "../notesMasters/notesMaster1.xml"),
    ]);
    let content_extra = format!(
        r#"<Override PartName="/ppt/notesSlides/notesSlide1.xml" ContentType="{PPTX_NOTES_TYPE}"/>"#
    );
    pptx_deck(
        &[first, second],
        "",
        &content_extra,
        &[
            ("ppt/notesSlides/notesSlide1.xml", notes.as_bytes()),
            (
                "ppt/notesSlides/_rels/notesSlide1.xml.rels",
                notes_rels.as_bytes(),
            ),
        ],
    )
}

/// Two slides whose first is stored at `ppt/slides2/slide1.xml`, outside the folder the
/// presentation's other slides are copied into.
#[must_use]
pub fn pptx_slide_outside() -> Vec<u8> {
    let outside = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Outside"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
    ));
    let inside = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    ));
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
        Some("rId6"),
        PPTX_SIZES,
    );
    let presentation_rels =
        pptx_presentation_rels_of(&["slides2/slide1.xml", "slides/slide2.xml"], true);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides2/slide1.xml", "ppt/slides/slide2.xml"],
        true,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    parts.extend(pptx_slide_parts(
        "ppt/slides2/slide1.xml",
        &outside,
        &pptx_slide_rels_with(false, ""),
    ));
    parts.extend(pptx_slide_parts(
        "ppt/slides/slide2.xml",
        &inside,
        &pptx_slide_rels_with(false, ""),
    ));
    pptx_package_of(Some(&types), parts)
}

/// Three slide entries whose middle one names a part the package does not hold, beside the parts of
/// the first and third slides.
#[must_use]
pub fn pptx_broken_slot() -> Vec<u8> {
    let first = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "First slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
    ));
    let third = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Third slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Gamma body"),
    ));
    let presentation = pptx_presentation_of(
        concat!(
            r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
            r#"<p:sldId id="258" r:id="rId5"/>"#,
        ),
        Some("rId6"),
        PPTX_SIZES,
    );
    let presentation_rels = pptx_presentation_rels_of(
        &[
            "slides/slide1.xml",
            "slides/slide9.xml",
            "slides/slide3.xml",
        ],
        true,
    );
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml", "ppt/slides/slide3.xml"],
        true,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    parts.extend(pptx_slide_parts(
        "ppt/slides/slide1.xml",
        &first,
        &pptx_slide_rels_with(false, ""),
    ));
    parts.extend(pptx_slide_parts(
        "ppt/slides/slide3.xml",
        &third,
        &pptx_slide_rels_with(false, ""),
    ));
    pptx_package_of(Some(&types), parts)
}

/// Two slides a presentation names through its relationships and no slide list at all.
#[must_use]
pub fn pptx_no_slide_list() -> Vec<u8> {
    let slides = pptx_titled_slides(&["First slide", "Second slide"]);
    let presentation = format!(
        concat!(
            "{}<p:presentation {}>",
            "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>",
            "<p:notesMasterIdLst><p:notesMasterId r:id=\"rId6\"/></p:notesMasterIdLst>",
            "{}",
            "</p:presentation>",
        ),
        DECLARATION, PPTX_NAMESPACES, PPTX_SIZES,
    );
    let presentation_rels =
        pptx_presentation_rels_of(&["slides/slide1.xml", "slides/slide2.xml"], true);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
        true,
        true,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.extend(pptx_notes_master_parts());
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// Two slides whose first holds speaker notes of two paragraphs, so a fragment copied across the
/// notes' lines is one the notes really hold.
#[must_use]
pub fn pptx_notes_two() -> Vec<u8> {
    let first = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "First slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Alpha body"),
    )))
    .with_rels(pptx_rel(
        "rId2",
        "notesSlide",
        "../notesSlides/notesSlide1.xml",
    ));
    let second = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Second slide"),
        pptx_text_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, "Beta body"),
    )));
    let notes = pptx_notes_slide_of(&["Note", "one"]);
    let notes_rels = pptx_rels_of(&[
        ("rId1", "slide", "../slides/slide1.xml"),
        ("rId2", "notesMaster", "../notesMasters/notesMaster1.xml"),
    ]);
    let content_extra = format!(
        r#"<Override PartName="/ppt/notesSlides/notesSlide1.xml" ContentType="{PPTX_NOTES_TYPE}"/>"#
    );
    pptx_deck(
        &[first, second],
        "",
        &content_extra,
        &[
            ("ppt/notesSlides/notesSlide1.xml", notes.as_bytes()),
            (
                "ppt/notesSlides/_rels/notesSlide1.xml.rels",
                notes_rels.as_bytes(),
            ),
        ],
    )
}

// ── pdf ─────────────────────────────────────────────────────────────────────────────────────
/// The font every PDF builder draws with: one of the fourteen every reader has, so no builder has
/// to embed one and the text layer is the file's own.
pub const PDF_FONT: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

/// A4 in points, the page size a case reads a placement against.
pub const PDF_PAGE: &str = "[0 0 595.28 841.89]";

fn pdf_group_form(pdf: &mut PdfObjects, group: &str, resources: &str, content: &[u8]) -> String {
    pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
             /Group << /S /Transparency {group} >> /Resources << {resources} >>"
        ),
        content,
    )
}

fn pdf_page(
    pdf: &mut PdfObjects,
    pages: &str,
    kids: &mut Vec<String>,
    content: &str,
    resources: &str,
    extra: &str,
) {
    let content = pdf.stream("", content.as_bytes());
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << {resources} >> /Contents {content}{extra} >>"
        ),
    );
    kids.push(page);
}

/// A PDF under construction: objects are numbered in the order they are reserved, so a page can
/// name the page tree that names it and the catalog can name a page tree written before it.
///
/// Shared with the comparison's own tests, which build the same document with its objects in a
/// different order to prove that object numbering is not part of the model.
#[derive(Default)]
pub struct PdfObjects {
    /// One slot per object, index 0 holding object 1; `None` is reserved but not yet written.
    bodies: Vec<Option<Vec<u8>>>,
}

impl PdfObjects {
    /// Reserve the next object number and return the `N 0 R` that names it.
    pub fn reserve(&mut self) -> String {
        self.bodies.push(None);
        format!("{} 0 R", self.bodies.len())
    }

    /// Write `body` as the object `reference` names.
    pub fn set(&mut self, reference: &str, body: impl Into<Vec<u8>>) {
        let number = reference
            .split(' ')
            .next()
            .and_then(|number| number.parse::<usize>().ok())
            .filter(|number| (1..=self.bodies.len()).contains(number))
            .expect("a reference this builder hands out names an object it reserved");
        self.bodies[number - 1] = Some(body.into());
    }

    /// Reserve an object and write it at once.
    pub fn push(&mut self, body: impl Into<Vec<u8>>) -> String {
        let reference = self.reserve();
        self.set(&reference, body);
        reference
    }

    /// A stream object: its dictionary — `entries` beside the `/Length` the data gives it — and
    /// its data, with the one end-of-line either side that is not part of the stream.
    pub fn stream(&mut self, entries: &str, data: &[u8]) -> String {
        let mut body = format!("<< /Length {} {entries} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.push(body)
    }

    /// The file: header, every object, the cross-reference table and the trailer. `entries` is
    /// whatever the trailer states beyond `/Size` and `/Root`, written as it stands.
    pub fn finish(self, root: &str, entries: &str) -> Vec<u8> {
        self.finish_at(root, entries, 0, None)
    }

    /// The same file with every cross-reference offset shifted by `shift`: an index that cannot be
    /// followed although every object is exactly where the body puts it.
    pub fn finish_shifted(self, root: &str, entries: &str, shift: usize) -> Vec<u8> {
        self.finish_at(root, entries, shift, None)
    }

    /// The same file with `startxref` naming `pointer` instead of the table it wrote.
    pub fn finish_pointing(self, root: &str, entries: &str, pointer: usize) -> Vec<u8> {
        self.finish_at(root, entries, 0, Some(pointer))
    }

    /// The file's body alone: no cross-reference table, no trailer, no `startxref`.
    pub fn finish_body_only(self) -> Vec<u8> {
        self.assemble().0
    }

    fn finish_at(self, root: &str, entries: &str, shift: usize, pointer: Option<usize>) -> Vec<u8> {
        let (mut pdf, offsets) = self.assemble();
        let start_xref = pdf.len();
        let size = offsets.len() + 1;
        pdf.extend_from_slice(format!("xref\n0 {size}\n").as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            pdf.extend_from_slice(format!("{:010} 00000 n \n", offset + shift).as_bytes());
        }
        let pointer = pointer.unwrap_or(start_xref);
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {size} /Root {root}{entries} >>\nstartxref\n{pointer}\n%%EOF\n"
            )
            .as_bytes(),
        );
        pdf
    }

    /// The header and every object, with the offset each begins at. A slot left empty is refused
    /// rather than written as an object no reader can use.
    fn assemble(&self) -> (Vec<u8>, Vec<usize>) {
        let objects = self
            .bodies
            .iter()
            .map(|body| {
                body.as_ref()
                    .expect("every reserved PDF object was written")
            })
            .collect::<Vec<&Vec<u8>>>();
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            pdf.extend_from_slice(object);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        (pdf, offsets)
    }
}

/// Two A4 pages, each drawing its own line with Helvetica — the input the page operations and the
/// text layer are exercised on.
#[must_use]
pub fn pdf_basic() -> Vec<u8> {
    let (pdf, _, catalog) = basic_pdf_objects();
    pdf.finish(&catalog, "")
}

/// The two-page document [`pdf_basic`] writes: its objects, the font every page draws with and the
/// catalog that names the page tree. The fixtures that damage its index write the same objects with
/// the damage they name.
fn basic_pdf_objects() -> (PdfObjects, String, String) {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    for (index, text) in ["Page one text", "Page two text"].iter().enumerate() {
        let content = pdf.stream(
            "",
            format!("BT /F1 24 Tf 72 {} Td ({text}) Tj ET", 760 - index * 24).as_bytes(),
        );
        let page = pdf.reserve();
        kids.push(page.clone());
        pdf.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
            ),
        );
    }
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    (pdf, font, catalog)
}

/// [`pdf_repeated_page`] with its box stated on the page tree and an annotation on the page when
/// `tree_box_and_annot`, so an action's second read of the page is observable through both.
fn repeated_page_document(tree_box_and_annot: bool) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Repeated page text) Tj ET");
    let annotation = tree_box_and_annot.then(|| {
        pdf.push(
            "<< /Type /Annot /Subtype /Text /Rect [50 50 60 60] /Contents (A repeated-page note) >>",
        )
    });
    let page = pdf.reserve();
    let page_box = if tree_box_and_annot {
        String::new()
    } else {
        format!(" /MediaBox {PDF_PAGE}")
    };
    let page_annots = annotation
        .map(|annotation| format!(" /Annots [{annotation}]"))
        .unwrap_or_default();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages}{page_box} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content}{page_annots} >>"
        ),
    );
    let tree_box = if tree_box_and_annot {
        format!(" /MediaBox {PDF_PAGE}")
    } else {
        String::new()
    };
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page} {page}] /Count 2{tree_box} >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A document whose page tree names one page object from two `/Kids` entries, so it reads as two
/// pages and an in-place action reaches the object once per name.
#[must_use]
pub fn pdf_repeated_page() -> Vec<u8> {
    repeated_page_document(false)
}

/// [`pdf_repeated_page`] with its box on the page tree and an annotation on the page.
#[must_use]
pub fn pdf_repeated_page_annotated() -> Vec<u8> {
    repeated_page_document(true)
}

// ── pdf: a damaged index, and streams whose length disagrees with their bytes ──────────────────
//
// pdf-lib never consults a file's cross-reference index: it walks the body object by object and
// recovers a stream from its own end marker. These are the files that walk has to answer for. Each
// is a document whose body is intact and whose index — or whose stated stream length — is not, so a
// reader that trusts the index refuses a file pdf-lib reads.

/// The description a damaged fixture carries: a recovered file keeps it, and the comparison reads
/// its four content-bearing entries.
const PDF_INFO: &str =
    "<< /Title (A title) /Author (An author) /Subject (A subject) /Keywords (k1, k2) >>";

/// The standard security handler's dictionary, in the shape a file that needs a password carries.
const ENCRYPTION_DICTIONARY: &str = "<< /Filter /Standard /V 1 /R 2 \
     /O <0000000000000000000000000000000000000000000000000000000000000000> \
     /U <0000000000000000000000000000000000000000000000000000000000000000> /P -44 >>";

/// [`pdf_basic`] with every cross-reference offset shifted by nine bytes: the index points beside
/// every object.
#[must_use]
pub fn pdf_damaged_shifted() -> Vec<u8> {
    let (mut pdf, _, catalog) = basic_pdf_objects();
    let info = pdf.push(PDF_INFO);
    pdf.finish_shifted(&catalog, &format!(" /Info {info}"), 9)
}

/// [`pdf_basic`]'s body with no index at all: no cross-reference table, no trailer, no `startxref`.
#[must_use]
pub fn pdf_damaged_no_index() -> Vec<u8> {
    basic_pdf_objects().0.finish_body_only()
}

/// [`pdf_basic`] with its index present and `startxref` naming zero.
#[must_use]
pub fn pdf_damaged_pointer() -> Vec<u8> {
    let (mut pdf, _, catalog) = basic_pdf_objects();
    let info = pdf.push(PDF_INFO);
    pdf.finish_pointing(&catalog, &format!(" /Info {info}"), 0)
}

/// [`pdf_basic`] whose trailer names the font as its root: not a catalog, so the root has to be
/// recovered from the body.
#[must_use]
pub fn pdf_damaged_root() -> Vec<u8> {
    let (pdf, font, _) = basic_pdf_objects();
    pdf.finish(&font, "")
}

/// [`pdf_basic`] holding a second catalog that names a page of its own, while the trailer names the
/// first: the root the file states is the one pdf-lib reads, so a recovery that took the last
/// catalog in the body would draw the orphan's page instead.
#[must_use]
pub fn pdf_two_catalogs() -> Vec<u8> {
    let (mut pdf, font, catalog) = basic_pdf_objects();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Orphan page text) Tj ET");
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let pages = pdf.push(format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"));
    let orphan = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    debug_assert_ne!(orphan, catalog, "the file states two catalogs");
    pdf.finish(&catalog, "")
}

/// A one-page PDF whose trailer states its catalog inline instead of naming it: a root pdf-lib
/// reads, and one this model reaches only once the catalog has a number of its own.
#[must_use]
pub fn pdf_inline_root() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.finish(&format!("<< /Type /Catalog /Pages {pages} >>"), "")
}

/// [`pdf_basic`] with a second revision appended that redefines page one's content, and an index
/// whose entry for that object still points at the first definition. The last definition in the body
/// wins, so the file draws the revised text.
#[must_use]
pub fn pdf_damaged_incremental() -> Vec<u8> {
    let (objects, _, catalog) = basic_pdf_objects();
    let first = objects.finish(&catalog, "");
    let stale = find(&first, b"3 0 obj").expect("the content object");
    let revised = b"BT /F1 24 Tf 72 760 Td (Revised text) Tj ET";
    let mut pdf = first.clone();
    pdf.extend_from_slice(b"3 0 obj\n");
    pdf.extend_from_slice(format!("<< /Length {} >>\nstream\n", revised.len()).as_bytes());
    pdf.extend_from_slice(revised);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    let table = pdf.len();
    pdf.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n3 1\n");
    pdf.extend_from_slice(format!("{stale:010} 00000 n \n").as_bytes());
    // The revision is an update of the first one, so its trailer names the first index.
    let previous = find(&first, b"\nxref\n").map_or(0, |at| at + 1);
    // The size the first revision states and the one this revision adds; neither parser reads it.
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size 8 /Root {catalog} /Prev {previous} >>\nstartxref\n{table}\n%%EOF\n"
        )
        .as_bytes(),
    );
    pdf
}

/// [`pdf_basic`] with its first content stream stating `length` instead of the bytes it holds: the
/// pdf-lib recovers the stream from its own end marker.
fn pdf_with_first_stream(first: impl Fn(&str) -> String) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    for (index, text) in ["Page one text", "Page two text"].iter().enumerate() {
        let data = format!("BT /F1 24 Tf 72 {} Td ({text}) Tj ET", 760 - index * 24);
        let content = if index == 0 {
            pdf.push(first(&data))
        } else {
            pdf.stream("", data.as_bytes())
        };
        let page = pdf.reserve();
        kids.push(page.clone());
        pdf.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
            ),
        );
    }
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF whose first content stream states a length ten bytes short of its own.
#[must_use]
pub fn pdf_damaged_length_short() -> Vec<u8> {
    pdf_with_first_stream(|data| format!("<< /Length 10 >>\nstream\n{data}\nendstream"))
}

/// A PDF whose first content stream states a length far longer than its own.
#[must_use]
pub fn pdf_damaged_length_long() -> Vec<u8> {
    pdf_with_first_stream(|data| format!("<< /Length 9999 >>\nstream\n{data}\nendstream"))
}

/// A PDF whose first content stream states no length at all.
#[must_use]
pub fn pdf_damaged_length_absent() -> Vec<u8> {
    pdf_with_first_stream(|data| format!("<< >>\nstream\n{data}\nendstream"))
}

/// One page drawing twelve lines from twelve content streams, each stating a length far longer than
/// its own: pdf-lib recovers every one, and the walk reads each to its own end marker.
#[must_use]
pub fn pdf_damaged_length_long_many() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let mut streams = Vec::new();
    for index in 1..=12 {
        let data = format!(
            "BT /F1 12 Tf 72 {} Td (Line {index}) Tj ET",
            800 - index * 14
        );
        streams.push(pdf.push(format!("<< /Length 9999 >>\nstream\n{data}\nendstream")));
    }
    let content = pdf.push(format!("[{}]", streams.join(" ")));
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// What a file whose objects live in an object stream states about its own index.
#[derive(Clone, Copy)]
enum ObjectStreamIndex {
    /// A cross-reference stream whose entries are correct, and a `startxref` that names it.
    Stated,
    /// The same file with `startxref` naming zero.
    Misplaced,
    /// No cross-reference stream at all: the root lives in the body and nowhere else.
    Absent,
    /// A correct index, and a container whose stated length is not its own.
    WrongContainerLength,
}

/// The payload an object stream of the modern shape holds: the header stating each object's number
/// and where its body begins, the bodies themselves, and the offset the bodies start at. `padding` is
/// that many spaces after the last body; neither parser reads them.
fn object_stream_payload(padding: usize) -> (Vec<u8>, usize, usize) {
    // The objects the container holds: the font, the page tree, the two pages and the catalog. Their
    // numbers are the ones the file gives them, after the two content streams and the container.
    let held = [
        (4_u32, PDF_FONT.to_string()),
        (
            5,
            "<< /Type /Pages /Kids [6 0 R 7 0 R] /Count 2 >>".to_string(),
        ),
        (
            6,
            format!(
                "<< /Type /Page /Parent 5 0 R /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 4 0 R >> >> /Contents 1 0 R >>"
            ),
        ),
        (
            7,
            format!(
                "<< /Type /Page /Parent 5 0 R /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 4 0 R >> >> /Contents 2 0 R >>"
            ),
        ),
        (8, "<< /Type /Catalog /Pages 5 0 R >>".to_string()),
    ];
    object_stream_container(&held, padding)
}

/// An object stream's own bytes: each object's number and where its body begins, then the bodies.
fn object_stream_container(held: &[(u32, String)], padding: usize) -> (Vec<u8>, usize, usize) {
    let mut header = String::new();
    let mut bodies = String::new();
    for (number, body) in held {
        header.push_str(&format!("{number} {} ", bodies.len()));
        bodies.push_str(body);
        bodies.push(' ');
    }
    let first = header.len();
    bodies.extend(std::iter::repeat_n(' ', padding));
    (format!("{header}{bodies}").into_bytes(), first, held.len())
}

/// A two-page PDF of the shape a modern file has: the ordinary objects live in one object stream and
/// the index is a cross-reference stream, both Flate-compressed.
fn pdf_object_stream(index: ObjectStreamIndex, padding: usize) -> Vec<u8> {
    pdf_with_object_stream(
        index,
        object_stream_payload(padding),
        " /Filter /FlateDecode",
        deflate_fixed,
        0,
    )
}

/// The body of an object stream: its dictionary, stating how many objects it holds, where their
/// bodies begin, the filter `filter` and the length `stated`, and then the bytes `data`.
#[must_use]
pub fn object_stream_body(
    held: usize,
    first: usize,
    filter: &str,
    stated: usize,
    data: &[u8],
) -> Vec<u8> {
    let mut body =
        format!("<< /Type /ObjStm /N {held} /First {first}{filter} /Length {stated} >>\nstream\n")
            .into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(b"\nendstream");
    body
}

/// A two-page PDF of the modern shape whose object stream states `payload` as `filter` and encodes it
/// with `encode`, and whose index stream `index` states.
fn pdf_with_object_stream(
    index: ObjectStreamIndex,
    (payload, first, held): (Vec<u8>, usize, usize),
    filter: &str,
    encode: impl Fn(&[u8]) -> Vec<u8>,
    cut: usize,
) -> Vec<u8> {
    let texts = ["Page one text", "Page two text"];
    let mut container = encode(&payload);
    // A container whose own bytes stop short of the encoder's end: the filter's data is cut, not the
    // objects it holds.
    container.truncate(container.len().saturating_sub(cut));
    let stated = match index {
        ObjectStreamIndex::WrongContainerLength => 7,
        _ => container.len(),
    };

    let mut pdf = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    for (position, text) in texts.iter().enumerate() {
        let data = format!("BT /F1 24 Tf 72 {} Td ({text}) Tj ET", 760 - position * 24);
        pdf_object(
            &mut pdf,
            &mut offsets,
            format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len()).as_bytes(),
        );
    }
    let container_body = object_stream_body(held, first, filter, stated, &container);
    let number = pdf_object(&mut pdf, &mut offsets, &container_body);

    if matches!(index, ObjectStreamIndex::Absent) {
        pdf.extend_from_slice(b"startxref\n0\n%%EOF\n");
        return pdf;
    }
    // The index stream's entries: the free head, the three objects written directly, the five the
    // container holds, and the index stream itself, which is the last number the file states.
    let offset = pdf_index_stream(&mut pdf, &offsets, held, number, " /Root 8 0 R");
    let pointer = match index {
        ObjectStreamIndex::Misplaced => 0,
        _ => offset,
    };
    pdf.extend_from_slice(format!("startxref\n{pointer}\n%%EOF\n").as_bytes());
    pdf
}

/// A PDF of the modern shape whose composite font lives in an object stream: the file names
/// `NotoSansCJKsc-Regular`, embeds no program for it, and maps its one code to 中.
///
/// This is the shape Word, Acrobat and InDesign write, and the one a name cannot be rewritten in: a
/// font dictionary inside a compressed object stream has no bytes in the body to replace.
#[must_use]
pub fn pdf_object_stream_composite_font() -> Vec<u8> {
    let content = "BT /F1 24 Tf 72 700 Td <0001> Tj ET";
    let to_unicode = "begincmap\n\
        1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
        1 beginbfchar <0001> <4E2D> endbfchar\n\
        endcmap";
    // The objects the container holds, numbered as the file numbers them: the two streams and the
    // container are written first, so the held objects start at four.
    let held = [
        (
            4_u32,
            "<< /Type /Font /Subtype /Type0 /BaseFont /NotoSansCJKsc-Regular \
             /Encoding /Identity-H /DescendantFonts [5 0 R] /ToUnicode 2 0 R >>"
                .to_string(),
        ),
        (
            5,
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /NotoSansCJKsc-Regular \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor 6 0 R /DW 1000 >>"
                .to_string(),
        ),
        (
            6,
            "<< /Type /FontDescriptor /FontName /NotoSansCJKsc-Regular /Flags 4 \
             /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 \
             /CapHeight 700 /StemV 80 >>"
                .to_string(),
        ),
        (7, "<< /Type /Pages /Kids [8 0 R] /Count 1 >>".to_string()),
        (
            8,
            format!(
                "<< /Type /Page /Parent 7 0 R /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 4 0 R /F2 10 0 R >> >> /Contents 1 0 R >>"
            ),
        ),
        (9, "<< /Type /Catalog /Pages 7 0 R >>".to_string()),
        // A simple font the file names and embeds nothing for, beside the composite one: the answer
        // states it too, and it is what proves a file read again still reports the faces it lacks.
        (
            10,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Baskerville >>".to_string(),
        ),
    ];
    let (payload, first, count) = object_stream_container(&held, 0);
    let mut pdf = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    for data in [content, to_unicode] {
        pdf_object(
            &mut pdf,
            &mut offsets,
            format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len()).as_bytes(),
        );
    }
    let container = deflate_fixed(&payload);
    let number = pdf_object(
        &mut pdf,
        &mut offsets,
        &object_stream_body(
            count,
            first,
            " /Filter /FlateDecode",
            container.len(),
            &container,
        ),
    );
    let offset = pdf_index_stream(&mut pdf, &offsets, held.len(), number, " /Root 9 0 R");
    pdf.extend_from_slice(format!("startxref\n{offset}\n%%EOF\n").as_bytes());
    pdf
}

/// A PDF whose composite font states a character map shaped like the ones real files carry: its Latin
/// labels first, in CID order, and its Han characters after them, hundreds of entries in all.
///
/// The page draws two of its labels and two of its Han codes, and each of the four is resolved on its
/// own: what the map states beyond them cannot change the picture. The Han characters are stated as
/// one range, which is how a real map states them, and the face is named under the subset tag a real
/// file writes.
#[must_use]
pub fn pdf_map_stating_its_latin_before_its_chinese() -> Vec<u8> {
    composite_map(false)
}

/// The same file, whose map states its Han range before its Latin labels: a legal map in the other
/// order, and the page it draws is the same page.
#[must_use]
pub fn pdf_map_stating_its_chinese_before_its_latin() -> Vec<u8> {
    composite_map(true)
}

/// A page drawing two of a map's Latin labels and two of its Han characters, with the map stated
/// `chinese_first` or with its labels first.
fn composite_map(chinese_first: bool) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    // The codes the page draws: two of the map's Latin labels, and two Han characters numbered after
    // them. The page shows four characters of a map that states four hundred and twenty.
    let drawn = "BT /F1 24 Tf 72 700 Td <0001> Tj <0002> Tj <0079> Tj <007A> Tj ET";
    let content = pdf.stream("", drawn.as_bytes());
    let labels = 120_u32;
    let han = 300_u32;
    let mut map =
        String::from("begincmap\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
    let labels_section = || {
        let mut section = format!("{labels} beginbfchar\n");
        for code in 1..=labels {
            // The Latin labels a CJK face carries: its punctuation, digits and letters.
            let character = 0x20 + code % 0x5F;
            let _ = writeln!(section, "<{code:04X}> <{character:04X}>");
        }
        section.push_str("endbfchar\n");
        section
    };
    // The Han characters as the one range a real map states them in: three hundred codes in twenty
    // bytes, which is what makes a map of a Chinese font compact.
    let range = format!(
        "1 beginbfrange\n<{:04X}> <{:04X}> <4E01>\nendbfrange\n",
        labels + 1,
        labels + han
    );
    if chinese_first {
        map.push_str(&range);
        map.push_str(&labels_section());
    } else {
        map.push_str(&labels_section());
        map.push_str(&range);
    }
    let _ = write!(map, "endcmap");
    let to_unicode = pdf.stream("", map.as_bytes());
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /NotoSansCJKsc-Regular /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    // A real file states the face under the six-letter subset tag its program was cut with, and the
    // renderer strips the tag before it compares: the name the file states and the name the set is
    // asked about are the same name without it.
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+NotoSansCJKsc-Regular /Encoding \
         /Identity-H /DescendantFonts [{descendant}] /ToUnicode {to_unicode} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /NotoSansCJKsc-Regular /Flags 4 \
         /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 \
         >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF whose composite font states a `/ToUnicode` map that states no character for the code its page
/// draws.
///
/// The map's stream states `/FlateDecode` and its bytes are not deflate: a damaged map, which the
/// renderer's own decoder tolerates as a map that states nothing. The file says which characters its
/// codes stand for and nothing here can learn them, so the answer says the map does not state the
/// characters its pages draw, rather than treating the font as one that states no map at all.
#[must_use]
pub fn pdf_map_that_states_no_character_for_its_codes() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 700 Td <0001> Tj ET");
    let map = pdf.stream(
        "/Filter /FlateDecode",
        b"1 beginbfchar\n<0001> <4E2D>\nendbfchar",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /SongtiSC-Regular /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /SongtiSC-Regular /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /SongtiSC-Regular /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF that draws one character with a program of its own and another with a face it embeds no
/// program for and states no collection for.
///
/// The first font is the file's own: its program draws a glyph and its map says the code means a
/// character the program's own character map does not state — the shape a CID subset has, whose
/// codes are glyph ids of one face. What such a face drew is what the file meant, and a set holding
/// nothing for it must not name its characters. The second font names a face nothing here holds, and
/// its map says which character its code stands for, so that character — and only it — is one
/// nothing drew.
#[must_use]
pub fn pdf_embedded_face_beside_one_nothing_draws() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    // The page draws the embedded face's character first, then the one nothing can draw.
    let content = pdf.stream(
        "",
        b"BT /F1 24 Tf 72 700 Td <0002> Tj /F2 24 Tf <0001> Tj ET",
    );
    let program = pdf.stream("", &drawing_face("FixtureHan", "e"));
    let embedded_map = pdf.stream("", "1 beginbfchar\n<0002> <4E2D>\nendbfchar".as_bytes());
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureHan /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let embedded = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureHan /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {embedded_map} >>"
    ));
    pdf.set(
        &descriptor,
        format!(
            "<< /Type /FontDescriptor /FontName /FixtureHan /Flags 4 /FontBBox [0 0 1000 1000] \
             /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 \
             /FontFile2 {program} >>"
        ),
    );
    let map = pdf.stream("", "1 beginbfchar\n<0001> <4E03>\nendbfchar".as_bytes());
    let absent_descriptor = pdf.reserve();
    let absent_descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /SongtiSC-Regular /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor \
         {absent_descriptor} /DW 1000 >>"
    ));
    let absent = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /SongtiSC-Regular /Encoding /Identity-H \
         /DescendantFonts [{absent_descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &absent_descriptor,
        "<< /Type /FontDescriptor /FontName /SongtiSC-Regular /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {embedded} /F2 {absent} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF naming a composite face it embeds no program for and states no `/ToUnicode` map for.
///
/// Its codes are glyph ids of the face it names and of no other, so a page drawn in any other face
/// shows letters the document never held: the answer names the face absent and says why its text
/// cannot be drawn elsewhere.
#[must_use]
pub fn pdf_composite_font_without_a_map() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 700 Td <0001> Tj ET");
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /SimSun /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /SimSun /Encoding /Identity-H \
         /DescendantFonts [{descendant}] >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /SimSun /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF naming one composite face it embeds no program for, whose own map states a space and a Han
/// character, and drawing both by code.
///
/// A space is a code like any other and states a character like any other. A pass that left it out of
/// its program would draw the glyph at the code's own id — the first glyph the pass owns — so a real
/// CJK page would show a glyph at every space and name nothing.
#[must_use]
pub fn pdf_composite_with_a_space_code() -> Vec<u8> {
    composite_with_map(
        "BT /F1 24 Tf 72 700 Td <00020003> Tj ET",
        "2 beginbfchar <0002> <0020> <0003> <4E2D> endbfchar",
    )
}

/// A PDF naming one composite face it embeds no program for, whose map states one character while the
/// page draws two codes.
///
/// The second code states no character, so it reaches no character map at all and the renderer draws
/// the glyph at the code's own id: the pass places a blank there rather than one of its own glyphs,
/// and the picture shows one letter rather than a second the file never stated.
#[must_use]
pub fn pdf_composite_with_a_code_its_map_states_nothing_for() -> Vec<u8> {
    composite_with_map(
        "BT /F1 24 Tf 72 700 Td <00010002> Tj ET",
        "1 beginbfchar <0001> <0041> endbfchar",
    )
}

/// A PDF naming one composite face it embeds no program for, whose own map states `map`'s characters
/// and whose page draws `drawn`.
fn composite_with_map(drawn: &str, map: &str) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", drawn.as_bytes());
    let map = pdf.stream(
        "",
        format!(
            "begincmap\n\
             1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
             {map}\n\
             endcmap"
        )
        .as_bytes(),
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureCodes /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureCodes /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureCodes /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF naming one composite face it embeds no program for, whose own map states a Latin letter and
/// a Han character, and drawing both.
///
/// The face it names is one no machine installs, so the page is drawn one character at a time: the
/// letter by the face the order reaches for Latin, the Han character by the face it reaches for Han.
/// It is what proves a page's picture is per character rather than per font.
#[must_use]
pub fn pdf_mixed_script_composite() -> Vec<u8> {
    mixed_script_composite(false, false)
}

/// The same page, with a map that also states two thousand Han characters the page never draws: what
/// proves a page's picture is a fact about the characters it draws rather than about its map.
#[must_use]
pub fn pdf_mixed_script_composite_with_a_wide_map() -> Vec<u8> {
    mixed_script_composite(true, false)
}

/// The same page drawn white on a black ground.
///
/// A page drawn in more than one pass is the page a person sees: the glyph a pass draws shows in the
/// colour it was drawn, and the black a pass that drew nothing at that place laid down does not erase
/// it. A picture that kept the darker pixel of the two would draw the ground over the text.
#[must_use]
pub fn pdf_mixed_script_composite_on_a_dark_page() -> Vec<u8> {
    mixed_script_composite(false, true)
}

/// A PDF drawing a Latin letter and a Han character in one composite face nothing holds, whose map
/// states `wide` thousand Han characters more than the page draws, on a white ground or on a black
/// one with white text.
fn mixed_script_composite(wide: bool, dark: bool) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let drawn = if dark {
        "0 0 0 rg 0 0 595.28 841.89 re f 1 1 1 rg BT /F1 24 Tf 72 700 Td <00010002> Tj ET"
    } else {
        "BT /F1 24 Tf 72 700 Td <00010002> Tj ET"
    };
    let content = pdf.stream("", drawn.as_bytes());
    let rest = if wide {
        "1 beginbfrange <1000> <17CF> <4E00> endbfrange\n"
    } else {
        ""
    };
    let map = pdf.stream(
        "",
        format!(
            "begincmap\n\
             1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
             2 beginbfchar <0001> <0041> <0002> <4E2D> endbfchar\n\
             {rest}endcmap"
        )
        .as_bytes(),
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureMixed /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureMixed /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureMixed /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF drawing two codes in one composite face nothing holds, the first of which the file's map
/// states as two characters.
///
/// A map entry stating two characters is a ligature or a sequence, not one glyph at the code's own
/// number: the page must draw what the face offers for it, and where nothing can draw it the answer
/// names the characters rather than showing a glyph the file never stated.
#[must_use]
pub fn pdf_composite_font_stating_two_characters_for_one_code() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 700 Td <00010002> Tj ET");
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          2 beginbfchar <0001> <00660069> <0002> <0041> endbfchar\n\
          endcmap",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureLigature /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureLigature /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureLigature /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF drawing one composite font's codes twice: `<0001>` twice in one run, then `<0002>` twice in
/// a later one.
///
/// A character drawn twice is a character drawn twice. The code is the same code, so the index it
/// falls back to states the same character both times, and the page draws it at both positions — a
/// reader that took the second sighting for a second character would name it undrawn and leave the
/// position blank. The first code states a Latin letter and the second a Han character, so the
/// picture says which glyph landed where, and the Latin one is drawn by any set this machine holds.
#[must_use]
pub fn pdf_one_code_drawn_twice() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream(
        "",
        b"BT /F1 24 Tf 1 0 0 1 72 700 Tm <00010001> Tj 1 0 0 1 172 700 Tm <00020002> Tj ET",
    );
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          2 beginbfchar <0001> <0041> <0002> <4E2D> endbfchar\n\
          endcmap",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureRepeated /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureRepeated /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureRepeated /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One composite font whose own `/CIDToGIDMap` sends two codes to one glyph, and a page drawing three.
///
/// The first two codes reach glyph 3 and state `A` and `B`: a viewer shows the one glyph the file's
/// map leads to at both positions, so the page draws the statement the face forms there at both. The
/// third code reaches a glyph of its own and states `B`, so the picture can say which character the
/// shared index drew. A reader that named the second character at a shared index would say the page
/// lost text it drew.
#[must_use]
pub fn pdf_two_codes_one_glyph() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream(
        "",
        b"BT /F1 24 Tf 1 0 0 1 72 700 Tm <0001> Tj 1 0 0 1 172 700 Tm <0002> Tj \
          1 0 0 1 272 700 Tm <0003> Tj ET",
    );
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          3 beginbfchar <0001> <0041> <0002> <0042> <0003> <0042> endbfchar\n\
          endcmap",
    );
    // One glyph id per CID from 0: CID 1 and CID 2 both reach glyph 3, and CID 3 reaches glyph 4.
    let to_gid = pdf.stream("", &[0, 0, 0, 3, 0, 3, 0, 4]);
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureAliased /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /CIDToGIDMap {to_gid} /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureAliased /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureAliased /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One composite font whose own `/CIDToGIDMap` sends every one of `codes` to one glyph, and a page
/// drawing them in the stated order, one per position.
///
/// `statements` is what each code's `/ToUnicode` map states, as a string of characters, and `None` for
/// a code it states nothing for. Every code falls back to the same glyph, which is what a viewer shows
/// at each of their positions; the statements are what says which characters it stands for. The codes
/// are drawn a hundred points apart so the picture can tell one position from the next.
#[must_use]
pub fn pdf_codes_sharing_one_glyph(codes: &[u16], statements: &[Option<&str>]) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let mut text = String::from("BT /F1 24 Tf ");
    for (position, code) in codes.iter().enumerate() {
        text.push_str(&format!(
            "1 0 0 1 {} 700 Tm <{code:04X}> Tj ",
            72 + 100 * position
        ));
    }
    text.push_str("ET");
    let content = pdf.stream("", text.as_bytes());
    let mut cmap =
        String::from("begincmap\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
    let stated: Vec<String> = codes
        .iter()
        .zip(statements)
        .filter_map(|(code, statement)| {
            statement.map(|characters| {
                let hex: String = characters
                    .encode_utf16()
                    .map(|unit| format!("{unit:04X}"))
                    .collect();
                format!("<{code:04X}> <{hex}>")
            })
        })
        .collect();
    cmap.push_str(&format!(
        "{} beginbfchar {} endbfchar\nendcmap",
        stated.len(),
        stated.join(" ")
    ));
    let map = pdf.stream("", cmap.as_bytes());
    let highest = codes.iter().copied().max().unwrap_or(0);
    let mut to_gid = vec![0_u8; 2 * (usize::from(highest) + 1)];
    for code in codes {
        let at = 2 * usize::from(*code);
        to_gid[at + 1] = 3;
    }
    let to_gid = pdf.stream("", &to_gid);
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureShared /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /CIDToGIDMap {to_gid} /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureShared /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureShared /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One composite font whose map states a character for its first code and nothing for its second,
/// with no `/CIDToGIDMap` of its own: the second code falls back to index 2.
///
/// The face a page draws it in carries a composite glyph at index 1 whose first component is index 2.
/// A program whose composite components start past the last *stated* index puts that component where
/// the silent code draws it, and the page shows a piece of another glyph's outline at a position the
/// file stated nothing for.
#[must_use]
pub fn pdf_silent_code_at_a_composite_glyph() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream(
        "",
        b"BT /F1 24 Tf 1 0 0 1 72 700 Tm <0001> Tj 1 0 0 1 172 700 Tm <0002> Tj ET",
    );
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          1 beginbfchar <0001> <0041> endbfchar\n\
          endcmap",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureSilent /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureSilent /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureSilent /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Two composite fonts stating one name, each with a map of its own, and a page drawing both.
///
/// A query carries the name alone, so a reader that lets the name stand makes one font of the two and
/// draws both codes from one map. Each font is given a name of its own, so each map says what its own
/// codes stand for and both are drawn: the first at `x` 72, the second at `x` 172, far enough apart
/// for the picture to say which is which.
#[must_use]
pub fn pdf_two_fonts_one_name() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream(
        "",
        b"BT 1 0 0 1 72 700 Tm /F1 24 Tf <0001> Tj 1 0 0 1 172 700 Tm /F2 24 Tf <0001> Tj ET",
    );
    let mut fonts = Vec::new();
    for character in ['\u{4E2D}', '\u{6587}'] {
        let map = pdf.stream(
            "",
            format!(
                "begincmap\n\
                 1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
                 1 beginbfchar <0001> <{:04X}> endbfchar\n\
                 endcmap",
                u32::from(character)
            )
            .as_bytes(),
        );
        let descriptor = pdf.reserve();
        let descendant = pdf.push(format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureTwin /CIDSystemInfo \
             << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor \
             {descriptor} /DW 1000 >>"
        ));
        fonts.push(pdf.push(format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureTwin /Encoding /Identity-H \
             /DescendantFonts [{descendant}] /ToUnicode {map} >>"
        )));
        pdf.set(
            &descriptor,
            "<< /Type /FontDescriptor /FontName /FixtureTwin /Flags 4 /FontBBox [0 0 1000 1000] \
             /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
        );
    }
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {} /F2 {} >> >> /Contents {content} >>",
            fonts[0], fonts[1]
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF whose composite font is named after one of the fourteen standard faces and embeds no
/// program for it, drawing a Latin letter and a Han character.
///
/// A composite font is never one of the fourteen, whatever its name resembles, so the file states a
/// font of its own and what its codes stand for. A reader that took the name for a standard face
/// would draw the page in the renderer's own face and name nothing; the two characters are resolved
/// one at a time, and the one no face in the set draws is named.
#[must_use]
pub fn pdf_standard_named_composite() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 700 Td <00010002> Tj ET");
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          2 beginbfchar <0001> <0041> <0002> <4E2D> endbfchar\n\
          endcmap",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Helvetica /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /Helvetica /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /Helvetica /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF whose one composite font embeds a program drawing two glyphs and whose page draws a code the
/// program has no glyph for.
///
/// The file's own program drew the first code as its own glyph, so that character is not named; the
/// second code names a character through the map and its glyph id is the program's own empty one, so
/// that character — and only it — is one the file's own program could not draw.
#[must_use]
pub fn pdf_embedded_face_drawing_nothing_for_one_code() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 700 Td <00010002> Tj ET");
    // Glyph 1 is a blank and glyph 2 draws `e`; a code whose glyph id is the blank is a code the
    // program drew nothing for.
    let program = pdf.stream("", &drawing_face("FixtureHan", "e"));
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          2 beginbfchar <0001> <4E2D> <0002> <0065> endbfchar\n\
          endcmap",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureHan /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureHan /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        format!(
            "<< /Type /FontDescriptor /FontName /FixtureHan /Flags 4 /FontBBox [0 0 1000 1000] \
             /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 \
             /FontFile2 {program} >>"
        ),
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// The characters `pdf_map_of_many_characters` states, in the order its map states them: nine
/// thousand Han characters, a map far larger than a page's own text, which the page draws in one
/// picture — and which a set that draws none of them names up to `render.report_names_max`, counting
/// the rest.
pub const MANY_CHARACTERS: std::ops::RangeInclusive<u32> = 0x4E00..=0x4E00 + 8999;

/// The index the fonts of `pdf_fonts_reaching_the_last_index` draw at: the last a program can state,
/// because a program's glyph count is a `u16`.
pub const LAST_INDEX: u16 = u16::MAX - 1;

/// The composite fonts `pdf_fonts_reaching_the_last_index` states: one more than the glyphs
/// `render.program_glyphs_max` affords a page at the index they all draw at. Derived, so a change to
/// the bound cannot leave the test with too few fonts to reach it.
#[must_use]
pub fn fonts_at_the_last_index() -> usize {
    let bound = crate::vocabulary::vocabulary().render.program_glyphs_max;
    bound / (usize::from(LAST_INDEX) + 1) + 1
}

/// A PDF whose composite fonts each draw one code at `LAST_INDEX`, each stating a different character
/// for it.
///
/// A pass states one glyph per index the renderer falls back to, so each of these fonts costs a page
/// 65 535 glyphs however short its text is: four of them are all `render.program_glyphs_max` affords.
/// The page draws the first four and names the fifth, so a file whose codes fall back to high indices
/// costs the page its bound rather than a program the size of the file.
#[must_use]
pub fn pdf_fonts_reaching_the_last_index() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let mut drawn = String::from("BT");
    let mut fonts = Vec::new();
    for index in 0..fonts_at_the_last_index() {
        let character = character_at(index);
        let map = pdf.stream(
            "",
            format!(
                "begincmap\n\
                 1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
                 1 beginbfchar <{LAST_INDEX:04X}> <{:04X}> endbfchar\n\
                 endcmap",
                u32::from(character)
            )
            .as_bytes(),
        );
        let descriptor = pdf.reserve();
        let name = format!("FixtureLast{index}");
        let descendant = pdf.push(format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo \
             << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor \
             {descriptor} /DW 1000 >>"
        ));
        fonts.push(pdf.push(format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H \
             /DescendantFonts [{descendant}] /ToUnicode {map} >>"
        )));
        pdf.set(
            &descriptor,
            format!(
                "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [0 0 1000 1000] \
                 /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>"
            ),
        );
        // Each glyph is 24 points wide and stands 60 points from the last, so the page's ink says
        // which of them were drawn.
        let x = 72 + 60 * index;
        drawn.push_str(&format!(
            " 1 0 0 1 {x} 700 Tm /F{} 24 Tf <{LAST_INDEX:04X}> Tj",
            index + 1
        ));
    }
    drawn.push_str(" ET");
    let content = pdf.stream("", drawn.as_bytes());
    let resources = fonts
        .iter()
        .enumerate()
        .map(|(index, font)| format!("/F{} {font}", index + 1))
        .collect::<Vec<_>>()
        .join(" ");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << {resources} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// The character the font at `index` of `pdf_fonts_reaching_the_last_index` states: `A`, `B`, and so
/// on.
#[must_use]
pub fn character_at(index: usize) -> char {
    char::from(b'A' + u8::try_from(index).expect("a handful of fonts"))
}

/// A PDF whose composite font states nine thousand characters and draws all of them.
///
/// A real CJK map holds thousands of entries, and every one the page draws is drawn: the survey
/// records the index each code falls back to and the character the map states for it, and the plan
/// chooses a face for each. A set that draws none of them names them, capped at
/// `render.report_names_max` with the rest counted, so the answer stays a sentence rather than a
/// page's worth of names.
#[must_use]
pub fn pdf_map_of_many_characters() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let first = *MANY_CHARACTERS.start();
    let codes = MANY_CHARACTERS.clone().count();
    let mut drawn = String::from("BT /F1 4 Tf 12 800 Td <");
    for code in 1..=codes {
        drawn.push_str(&format!("{code:04X}"));
    }
    drawn.push_str("> Tj ET");
    let content = pdf.stream("", drawn.as_bytes());
    let map = pdf.stream(
        "",
        format!(
            "begincmap\n\
             1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
             1 beginbfrange\n<0001> <{codes:04X}> <{first:04X}>\nendbfrange\n\
             endcmap"
        )
        .as_bytes(),
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureMany /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureMany /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureMany /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF naming one simple face it embeds no program for and drawing with it.
///
/// The file states no flags, so the renderer asks about it as a Helvetica; the only font that asks
/// that way is this one, which is what lets the question be traced back to the name the file states.
#[must_use]
pub fn pdf_simple_font_without_a_program() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 700 Td (Hello) Tj ET");
    let font = pdf.push("<< /Type /Font /Subtype /Type1 /BaseFont /Baskerville >>");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF naming more simple faces than one report line names, and embedding a program for none of
/// them: what the answer's own bound on a file's list of names is exercised with.
#[must_use]
pub fn pdf_many_simple_faces() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let mut fonts = String::new();
    let mut drawn = String::new();
    for (index, name) in [
        "Baskerville",
        "Bodoni",
        "Charter",
        "Cochin",
        "Futura",
        "Georgia",
        "GillSans",
        "Optima",
        "Palatino",
        "Rockwell",
    ]
    .iter()
    .enumerate()
    {
        let font = pdf.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{name} >>"
        ));
        let key = format!("F{}", index + 1);
        fonts.push_str(&format!("/{key} {font} "));
        drawn.push_str(&format!(
            "BT /{key} 12 Tf 72 {} Td (face) Tj ET ",
            700 - index * 20
        ));
    }
    let content = pdf.stream("", drawn.as_bytes());
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE}              /Resources << /Font << {fonts}>> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A PDF whose objects live in an object stream, with a correct index.
#[must_use]
pub fn pdf_object_stream_stated() -> Vec<u8> {
    pdf_object_stream(ObjectStreamIndex::Stated, 0)
}

/// The same file with `startxref` naming zero: the index is there and cannot be found.
#[must_use]
pub fn pdf_damaged_object_stream() -> Vec<u8> {
    pdf_object_stream(ObjectStreamIndex::Misplaced, 0)
}

/// The same file with no cross-reference stream: nothing states the root but the body.
#[must_use]
pub fn pdf_damaged_index_stream() -> Vec<u8> {
    pdf_object_stream(ObjectStreamIndex::Absent, 0)
}

/// The same file whose object stream states a length seven bytes instead of its own.
#[must_use]
pub fn pdf_damaged_object_stream_length() -> Vec<u8> {
    pdf_object_stream(ObjectStreamIndex::WrongContainerLength, 0)
}

/// The same modern shape whose container is ASCII-hex encoded. `ASCIIHexDecode` is a filter the
/// engine decodes itself rather than through the object model, so this file exercises that decoder
/// end to end through the recorded comparison.
#[must_use]
pub fn pdf_object_stream_ascii_hex() -> Vec<u8> {
    pdf_with_object_stream(
        ObjectStreamIndex::Stated,
        object_stream_payload(0),
        " /Filter /ASCIIHexDecode",
        ascii_hex,
        0,
    )
}

/// Where a truncated container is cut: `padding` bytes of payload stand after the last body, so a cut
/// that costs the decoder's own tail does not take the objects with it, and `cut` bytes are taken off
/// the end of the filter's data.
struct Truncation {
    padding: usize,
    cut: usize,
}

/// The modern shape whose container stops short of its own end: the filter's data is cut `cut` bytes
/// from the end, which pdf-lib's decoder reads as far as it goes, so the objects it holds are
/// found and the file is edited rather than refused.
fn pdf_object_stream_truncated(
    filter: &str,
    encode: impl Fn(&[u8]) -> Vec<u8>,
    truncation: Truncation,
) -> Vec<u8> {
    pdf_with_object_stream(
        ObjectStreamIndex::Stated,
        object_stream_payload(truncation.padding),
        filter,
        encode,
        truncation.cut,
    )
}

/// A two-page PDF whose container states `RunLengthDecode` data that stops two bytes before its own
/// end marker. pdf-lib decodes the runs it holds and produces a two-page file.
#[must_use]
pub fn pdf_object_stream_truncated_run_length() -> Vec<u8> {
    pdf_object_stream_truncated(
        " /Filter /RunLengthDecode",
        run_length,
        Truncation { padding: 0, cut: 2 },
    )
}

/// The same file whose Flate data stops four bytes before its own end — the checksum, which neither
/// side reads — so the container decodes whole and the file is edited.
#[must_use]
pub fn pdf_object_stream_truncated_flate() -> Vec<u8> {
    pdf_object_stream_truncated(
        " /Filter /FlateDecode",
        deflate_fixed,
        Truncation { padding: 0, cut: 4 },
    )
}

/// The same file whose LZW data stops two bytes before its own end. pdf-lib's decoder pads the
/// block a stream ends inside with zero codes, so a container it decodes only partly is still expanded
/// — the objects it holds are found — rather than carried as the bytes it states. The padding after
/// the last body is what the cut costs, so the objects themselves are whole.
#[must_use]
pub fn pdf_object_stream_truncated_lzw() -> Vec<u8> {
    pdf_object_stream_truncated(
        " /Filter /LZWDecode",
        lzw,
        Truncation {
            padding: 64,
            cut: 2,
        },
    )
}

/// `data` in the runs a `RunLengthDecode` filter reads: literal runs of at most 128 bytes, then the end
/// marker.
fn run_length(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 128 + 1);
    for chunk in data.chunks(128) {
        out.push(u8::try_from(chunk.len()).expect("a run of at most 128 bytes") - 1);
        out.extend_from_slice(chunk);
    }
    out.push(0x80);
    out
}

/// `data` in the hexadecimal digits an `ASCIIHexDecode` filter reads.
fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut hex = Vec::with_capacity(data.len() * 2);
    for byte in data {
        hex.extend_from_slice(format!("{byte:02X}").as_bytes());
    }
    hex
}

/// `data` in the codes an `LZWDecode` filter reads with the format's default `/EarlyChange`: a table
/// that grows one code early, codes that widen to twelve bits at the most, and an end marker at the
/// width the last code leaves, so the decoder stops where the data does rather than padding a block.
#[must_use]
pub fn lzw(data: &[u8]) -> Vec<u8> {
    lzw_codes(&lzw_states(data))
}

/// `data` as the codes an `LZWDecode` filter reads, each with the width the decoder reads it at, so a
/// fixture can state what its payload exercises rather than only what it decodes to.
fn lzw_states(data: &[u8]) -> Vec<(u16, u32)> {
    lzw_states_with(data, 1.0)
}

/// [`lzw_states`] with `early_change` stated, which moves where the table's width grows.
fn lzw_states_with(data: &[u8], early_change: f64) -> Vec<(u16, u32)> {
    let mut table: HashMap<Vec<u8>, u16> = HashMap::new();
    let mut next = 258_usize;
    let mut current: Vec<u8> = Vec::new();
    let mut codes: Vec<u16> = Vec::new();
    for &byte in data {
        let mut candidate = current.clone();
        candidate.push(byte);
        if candidate.len() == 1 || table.contains_key(&candidate) {
            current = candidate;
            continue;
        }
        codes.push(statement(&table, &current));
        // A table at its last entry keeps the codes it states: no fixture here needs a clear code.
        if next < 4096 {
            table.insert(
                candidate,
                u16::try_from(next).expect("a code below the table's size"),
            );
            next += 1;
        }
        current = vec![byte];
    }
    if !current.is_empty() {
        codes.push(statement(&table, &current));
    }
    codes.push(257);
    let widths = lzw_widths(codes.len(), early_change);
    codes.into_iter().zip(widths).collect()
}

/// The width pdf-lib's decoder reads each of `count` codes at with `early_change` stated: nine
/// bits, moved by the decoder's own rule for every code it reads past the first, and never past
/// twelve. The decoder states an entry for every code it reads past the first, so the width of a code
/// is the one the code before it left — which is what makes an end marker written at the last code's
/// own width a bit narrow. The rule is the decoder's rather than a second copy of it, so a fixture
/// cannot state a width this decoder does not read.
fn lzw_widths(count: usize, early_change: f64) -> Vec<u32> {
    let mut width = 9;
    (0..count)
        .map(|index| {
            let stated = width;
            if index > 0 {
                width = crate::writing::pdf::lzw::grown(258 + index, early_change, width);
            }
            stated
        })
        .collect()
}

/// The codes as an `LZWDecode` stream states them: most significant bit first, padded to a whole byte.
/// A stream that states no end-of-data code is one the decoder pads with zero codes, which is how a
/// cut container is stated.
#[must_use]
pub fn lzw_codes(codes: &[(u16, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cached = 0_u32;
    let mut bits = 0_u32;
    for &(code, width) in codes {
        cached = cached << width | u32::from(code);
        bits += width;
        while bits >= 8 {
            bits -= 8;
            out.push(u8::try_from(cached >> bits & 0xFF).unwrap_or_default());
        }
    }
    if bits > 0 {
        out.push(u8::try_from(cached << (8 - bits) & 0xFF).unwrap_or_default());
    }
    out
}

/// The code `sequence` states: a literal byte is itself, and a longer sequence is its own table entry.
fn statement(table: &HashMap<Vec<u8>, u16>, sequence: &[u8]) -> u16 {
    match sequence {
        [byte] => u16::from(*byte),
        _ => table[sequence],
    }
}

/// The modern shape whose container states `LZWDecode`, whose table grows a code early. The filler
/// past the last body takes the container past the five hundred and eleventh code, where the width
/// grows from nine bits to ten, so the file exercises the table's growth rather than only its
/// literals.
#[must_use]
pub fn pdf_object_stream_lzw() -> Vec<u8> {
    let (mut payload, first, held) = object_stream_payload(0);
    // A deterministic sequence neither parser reads, long enough that the filter cannot state it as a
    // handful of table references.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    payload.extend((0..700).map(|_| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        u8::try_from(state & 0xFF).unwrap_or_default()
    }));
    debug_assert!(
        lzw_states(&payload).iter().any(|&(_, width)| width > 9),
        "the filler takes the code width past nine bits"
    );
    pdf_with_object_stream(
        ObjectStreamIndex::Stated,
        (payload, first, held),
        " /Filter /LZWDecode",
        lzw,
        0,
    )
}

/// The same file whose container states a `/Predictor` beside the filter. pdf-lib's decoder reads
/// `/EarlyChange` and nothing else, so it decodes the objects the container holds from the bytes the
/// filter states; the engine reads it the same way.
#[must_use]
pub fn pdf_object_stream_lzw_predictor() -> Vec<u8> {
    pdf_with_object_stream(
        ObjectStreamIndex::Stated,
        object_stream_payload(0),
        " /Filter /LZWDecode /DecodeParms << /Predictor 12 /Columns 4 >>",
        lzw,
        0,
    )
}

/// The same file whose container states `/EarlyChange 33554173`, the number the file writes and
/// pdf-lib reads exactly. A single-precision read rounds it to 33554172, which moves the code width
/// a code later; the fixture states its widths from the number the file writes, so the container is
/// the objects it holds.
#[must_use]
pub fn pdf_object_stream_lzw_early_change() -> Vec<u8> {
    pdf_with_object_stream(
        ObjectStreamIndex::Stated,
        object_stream_payload(0),
        " /Filter /LZWDecode /DecodeParms << /EarlyChange 33554173 >>",
        |data| {
            let states = lzw_states_with(data, 33_554_173.0);
            let rounded = lzw_states_with(data, 33_554_172.0);
            debug_assert!(
                states
                    .iter()
                    .map(|&(_, width)| width)
                    .ne(rounded.iter().map(|&(_, width)| width)),
                "a single-precision read of the entry states different widths"
            );
            lzw_codes(&states)
        },
        0,
    )
}

/// The modern shape whose index stream states `filter` and an `/Encrypt` the file holds, with no
/// `trailer` dictionary of its own and an empty body: the index stream is the only statement of the
/// catalog and of the encryption.
fn pdf_index_stream_stating(filter: &str) -> Vec<u8> {
    let texts = ["Page one text", "Page two text"];
    let (payload, first, held) = object_stream_payload(0);
    let mut pdf = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    for (position, text) in texts.iter().enumerate() {
        let data = format!("BT /F1 24 Tf 72 {} Td ({text}) Tj ET", 760 - position * 24);
        pdf_object(
            &mut pdf,
            &mut offsets,
            format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len()).as_bytes(),
        );
    }
    let container = lzw(&payload);
    pdf_object(
        &mut pdf,
        &mut offsets,
        &object_stream_body(
            held,
            first,
            " /Filter /LZWDecode",
            container.len(),
            &container,
        ),
    );
    // The encryption dictionary takes a number above the objects the container holds, which the file
    // never writes as objects of its own.
    let encrypt = offsets.len() + held + 2;
    write_object(&mut pdf, encrypt, ENCRYPTION_DICTIONARY.as_bytes());
    let offset = pdf.len();
    let index = offsets.len() + held + 1;
    let index_body = format!(
        "<< /Type /XRef /Size {} /W [1 4 2] /Root 8 0 R /Encrypt {encrypt} 0 R{filter} /Length 0 \
         >>\nstream\n\nendstream",
        encrypt + 1
    );
    write_object(&mut pdf, index, index_body.as_bytes());
    pdf.extend_from_slice(format!("startxref\n{offset}\n%%EOF\n").as_bytes());
    pdf
}

/// A modern file whose index stream states `/Encrypt` and an `LZWDecode` body that is empty. An empty
/// stream decodes to the block of zero codes pdf-lib pads it with, so the index stream is
/// decoded rather than carried and its `/Encrypt` is adopted: the file needs a password.
#[must_use]
pub fn pdf_object_stream_empty_lzw_index() -> Vec<u8> {
    pdf_index_stream_stating(" /Filter /LZWDecode")
}

/// The same file whose index stream states a filter neither side reads: the body is not decoded, so
/// the stream is carried as the bytes it states, its `/Encrypt` is never adopted, and the file is the
/// unencrypted one its body states.
#[must_use]
pub fn pdf_object_stream_undecodable_index() -> Vec<u8> {
    pdf_index_stream_stating(" /Filter /NotAFilter")
}

/// The modern shape whose container's body is an empty `LZWDecode` stream. An empty stream decodes to
/// the block of zero codes pdf-lib pads it with, so the container is expanded rather than
/// carried as the bytes it states: the entries its zero block states are read and none is placed, and
/// the objects it claims are the walk's own count rather than the file's unread claim.
#[must_use]
pub fn pdf_object_stream_empty_lzw() -> Vec<u8> {
    pdf_with_object_stream(
        ObjectStreamIndex::Stated,
        object_stream_payload(0),
        " /Filter /LZWDecode",
        |_| Vec::new(),
        0,
    )
}

/// The modern shape whose object stream decodes to far more than the file that holds it: the class
/// a bound charged in the file's own bytes would refuse. The 256 KiB of padding compress to a few
/// kilobytes, so the container decodes to more than sixty-four times the file's own length.
#[must_use]
pub fn pdf_object_stream_inflated() -> Vec<u8> {
    let pdf = pdf_object_stream(ObjectStreamIndex::Stated, 256 * 1024);
    debug_assert!(
        pdf.len() * 64 < 256 * 1024,
        "the padding decodes to more than sixty-four times the file"
    );
    pdf
}

/// [`pdf_basic`] with an encryption dictionary and a shifted index: the file still says it needs a
/// password.
#[must_use]
pub fn pdf_damaged_encrypted() -> Vec<u8> {
    let (mut pdf, _, catalog) = basic_pdf_objects();
    let encrypt = pdf.push(ENCRYPTION_DICTIONARY);
    pdf.finish_shifted(&catalog, &format!(" /Encrypt {encrypt}"), 3)
}

/// The modern shape with a container whose bytes cannot be decoded — what an encrypted PDF 1.5 file
/// looks like, its objects being ciphertext — and the encryption dictionary still stated by the
/// index stream. The file says it needs a password although its body cannot be read.
#[must_use]
pub fn pdf_damaged_encrypted_container() -> Vec<u8> {
    const HELD: usize = 5;
    let mut pdf = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    let data = b"BT /F1 24 Tf 72 760 Td (A secret page) Tj ET";
    let mut content = format!("<< /Length {} >>\nstream\n", data.len()).into_bytes();
    content.extend_from_slice(data);
    content.extend_from_slice(b"\nendstream");
    pdf_object(&mut pdf, &mut offsets, &content);
    // A container of bytes that are not a compressed stream, as ciphertext under `/FlateDecode` is
    // not: the walk cannot expand it, and what it holds is unknown.
    let ciphertext: Vec<u8> = (0..=255_u8).cycle().take(512).collect();
    let container = object_stream_body(
        HELD,
        40,
        " /Filter /FlateDecode",
        ciphertext.len(),
        &ciphertext,
    );
    let container_number = pdf_object(&mut pdf, &mut offsets, &container);
    let encrypt = pdf_object(&mut pdf, &mut offsets, ENCRYPTION_DICTIONARY.as_bytes());
    // The root is one of the objects the container holds, as it is in a real encrypted file.
    let offset = pdf_index_stream(
        &mut pdf,
        &offsets,
        HELD,
        container_number,
        &format!(" /Root 8 0 R /Encrypt {encrypt} 0 R"),
    );
    pdf.extend_from_slice(format!("startxref\n{offset}\n%%EOF\n").as_bytes());
    pdf
}

/// [`pdf_basic`] with one more object after the trailer, numbered at the top of the range a number can
/// hold. The index is the one the file already states; the walk reads the extra object, and the
/// writer's own high-water mark cannot hold it.
#[must_use]
pub fn pdf_object_number_overflow() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(format!("\n{} 0 obj\nnull\nendobj\n", u32::MAX).as_bytes());
    pdf
}

/// [`pdf_basic`] cut inside its body: no recovery can account for the objects that are gone.
#[must_use]
pub fn pdf_damaged_body() -> Vec<u8> {
    first_percent(&pdf_basic(), 55)
}

/// Two A4 pages whose font object states a body that does not parse, with an `endobj` after it: the
/// pdf-lib's parser keeps those bytes and copies them out, and so does the engine.
#[must_use]
pub fn pdf_body_unparsable() -> Vec<u8> {
    two_pages(
        "<< /Type /Font /Subtype /Type1 /BaseFont !! broken",
        None,
        None,
    )
}

/// Two A4 pages, each drawing one line. `font` is the font object's body; `damaged` states, for the
/// page at that index, a body of its own in place of the intact page's; and `catalog` replaces the
/// catalog the builder writes. A replaced body may name `{pages}`, `{font}`, `{content}` and
/// `{media}`, which the builder substitutes.
fn two_pages(font: &str, damaged: Option<(usize, &str)>, catalog: Option<&str>) -> Vec<u8> {
    two_pages_with(font, damaged, catalog, PAGES_BODY)
}

/// The page-tree root the two-page scaffold states.
const PAGES_BODY: &str = "<< /Type /Pages /Kids [{kids}] /Count {count} >>";

/// [`two_pages`] with a page-tree root of its own, stating `{kids}` and `{count}`.
fn two_pages_with(
    font: &str,
    damaged: Option<(usize, &str)>,
    catalog: Option<&str>,
    pages_body: &str,
) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(font);
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    for (index, text) in ["Page one text", "Page two text"].iter().enumerate() {
        let content = pdf.stream(
            "",
            format!("BT /F1 24 Tf 72 {} Td ({text}) Tj ET", 760 - index * 24).as_bytes(),
        );
        let page = pdf.reserve();
        kids.push(page.clone());
        let body = match damaged {
            Some((at, body)) if at == index => body
                .replace("{pages}", &pages)
                .replace("{font}", &font)
                .replace("{content}", &content)
                .replace("{media}", PDF_PAGE),
            _ => format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
            ),
        };
        pdf.set(&page, body);
    }
    pdf.set(
        &pages,
        pages_body
            .replace("{kids}", &kids.join(" "))
            .replace("{count}", &kids.len().to_string()),
    );
    let catalog = match catalog {
        Some(body) => body.replace("{pages}", &pages),
        None => format!("<< /Type /Catalog /Pages {pages} >>"),
    };
    let catalog = pdf.push(catalog);
    pdf.finish(&catalog, "")
}

/// Two A4 pages, the last of which states a body that does not parse: pdf-lib keeps that page as
/// the bytes it states, so its own walk finds only the first page and produces a file holding it.
#[must_use]
pub fn pdf_page_unparsable() -> Vec<u8> {
    two_pages(
        PDF_FONT,
        Some((
            1,
            "<< /Type /Page /Parent {pages} /MediaBox {media} !! broken >>",
        )),
        None,
    )
}

/// Two A4 pages, the last of which states a value nested past the depth the engine's scan builds: the
/// page is carried as the bytes it states, so the same walk finds only the first page.
#[must_use]
pub fn pdf_page_past_the_depth() -> Vec<u8> {
    let depth = crate::vocabulary::vocabulary().engine.object_depth_max + 1;
    let mut deep = String::with_capacity(2 * depth + 1);
    for _ in 0..depth {
        deep.push('[');
    }
    deep.push('0');
    for _ in 0..depth {
        deep.push(']');
    }
    two_pages(
        PDF_FONT,
        Some((
            1,
            &format!("<< /Type /Page /Parent {{pages}} /MediaBox {{media}} /Deep {deep} >>"),
        )),
        None,
    )
}

/// Two A4 pages, the first of which names a font object the file does not hold: pdf-lib leaves
/// that reference dangling in what it writes, and so does the engine.
#[must_use]
pub fn pdf_dangling_reference() -> Vec<u8> {
    two_pages(
        PDF_FONT,
        Some((
            0,
            "<< /Type /Page /Parent {pages} /MediaBox {media} \
             /Resources << /Font << /F1 99 0 R >> >> /Contents {content} >>",
        )),
        None,
    )
}

/// A file whose page tree names itself: `traverse` recurses until the stack overflows, and the load
/// turns that into the refusal both sides print.
#[must_use]
pub fn pdf_page_tree_names_itself() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{pages}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Two A4 pages whose page-tree root states no `/Type /Pages`: pdf-lib has no `traverse` for such
/// a root, so both sides refuse the file.
#[must_use]
pub fn pdf_page_tree_root_without_type() -> Vec<u8> {
    two_pages_with(PDF_FONT, None, None, "<< /Kids [{kids}] /Count {count} >>")
}

/// Two A4 pages whose catalog states no `/Type`: pdf-lib builds a catalog only for a dictionary
/// that says it is one, so both sides refuse the file.
#[must_use]
pub fn pdf_catalog_without_type() -> Vec<u8> {
    two_pages(PDF_FONT, None, Some("<< /Pages {pages} >>"))
}

/// One A4 page whose `/Contents` is a dictionary rather than a stream: a turn carries it, and the
/// pdf-lib faults when an action appends to it.
#[must_use]
pub fn pdf_contents_dictionary() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let contents = pdf.push("<< /A 1 >>");
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {contents} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page whose `/Contents` names the page itself: a turn carries it, and pdf-lib
/// faults when an action appends to it.
#[must_use]
pub fn pdf_contents_self() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {page} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page under a page tree that names its inner `/Pages` node twice, so the page is reached
/// twice: pdf-lib's walk visits it twice and turns it twice, and so does this engine's.
#[must_use]
pub fn pdf_page_tree_named_twice() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let inner = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {inner} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &inner,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 /Parent {pages} >>"),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{inner} {inner}] /Count 2 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page whose page tree names the page dictionary itself rather than a reference to it: the
/// pdf-lib's walk takes it for a page and then has no reference to build one from, so it refuses
/// the file.
#[must_use]
pub fn pdf_page_dictionary_inline() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [<< /Type /Page /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>] /Count 1 >>"
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// The two-page file whose container decodes to eighty mebibytes.
#[must_use]
pub fn pdf_object_stream_decoding_eighty_mib() -> Vec<u8> {
    pdf_object_stream(ObjectStreamIndex::Stated, 80 * 1024 * 1024)
}

/// [`pdf_basic`] with an object numbered past a million that no page reaches.
#[must_use]
pub fn pdf_object_numbered_past_a_million() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(b"\n1000001 0 obj\nnull\nendobj\n");
    pdf
}

/// [`pdf_basic`] followed by `count` objects whose stream states a length far past the file and no
/// `endstream` of its own: every recovery reads to the end of the file and finds nothing, which is
/// what pdf-lib does too — it keeps each object as the bytes it states and turns the pages. A
/// walk that charges the whole file for each recovery refuses a file pdf-lib edits.
#[must_use]
pub fn pdf_many_damaged_streams(count: usize) -> Vec<u8> {
    let mut pdf = pdf_basic();
    for index in 0..count {
        pdf.extend_from_slice(
            format!(
                "\n{} 0 obj\n<< /Length 99999 >> stream\n{}\nendobj\n",
                100 + index,
                "x".repeat(40)
            )
            .as_bytes(),
        );
    }
    pdf
}

/// A modern file whose object stream states every entry at the same offset: the font the page draws
/// with is stated thirty-two times, each entry naming the same bytes. pdf-lib parses the entry
/// per offset the file states and produces, so an engine must read it rather than refuse it.
#[must_use]
pub fn pdf_object_stream_one_offset() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    // The font the container holds, numbered past every object the file states outside it.
    let held = 6_u32;
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {held} 0 R >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let entries = 32;
    let mut header = String::new();
    for _ in 0..entries {
        header.push_str(&format!("{held} 0 "));
    }
    let mut data = header.into_bytes();
    let first = data.len();
    data.extend_from_slice(PDF_FONT.as_bytes());
    pdf.stream(&format!("/Type /ObjStm /N {entries} /First {first}"), &data);
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// [`pdf_basic`] whose `/Kids` is stated as a reference that names a reference: pdf-lib's typed
/// lookup takes one step, finds a reference and faults at load; so does this engine.
#[must_use]
pub fn pdf_page_tree_kids_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let kids = pdf.push(format!("[{page}]"));
    let link = pdf.push(kids);
    pdf.set(&pages, format!("<< /Type /Pages /Kids {link} /Count 1 >>"));
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// The same file with the catalog's `/Pages` stated as a reference that names a reference: the
/// pdf-lib's typed lookup faults at load, and so does this engine.
#[must_use]
pub fn pdf_page_tree_root_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let link = pdf.push(pages);
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {link} >>"));
    pdf.finish(&catalog, "")
}

/// The same file with the page's `/MediaBox` stated as a reference that names a reference: the
/// pdf-lib's own `lookup` takes one step and its type check faults, and so does this engine.
#[must_use]
pub fn pdf_media_box_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let box_value = pdf.push(PDF_PAGE);
    let link = pdf.push(box_value);
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {link} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page stating `/CropBox null`. pdf-lib reads `/CropBox` with `lookupMaybe`, which
/// answers "no crop" for a null and falls back to the media box; this engine does the same rather
/// than fault on the entry.
#[must_use]
pub fn pdf_crop_box_null() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} /CropBox null \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page carrying a text field, whose catalog states `/AcroForm` as a reference that names a
/// reference. pdf-lib reads the form with a typed lookup, which takes one step and finds a
/// reference rather than the dictionary it wanted, so its fill faults; so does this engine.
#[must_use]
pub fn pdf_acroform_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 14 Tf 72 780 Td (A chained form) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let link = pdf.reserve();
    let acroform = pdf.reserve();
    let name = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
         /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{name}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(
        &acroform,
        format!(
            "<< /Fields [{name}] /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv {helvetica} >> >> >>"
        ),
    );
    pdf.set(&link, acroform);
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {link} >>"
    ));
    pdf.finish(&catalog, "")
}

/// One A4 page carrying the text field `name`, whose `/Parent` is a reference that names a further
/// reference. pdf-lib reads a field's inherited entries by ascending that chain with a typed
/// lookup, which takes one step and finds a reference rather than the dictionary it wanted, so its
/// fill faults before it applies a value; so does this engine. Everything else about the form is one
/// the fill would carry out, so the entry is the only reason it does not.
#[must_use]
pub fn pdf_field_parent_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 14 Tf 72 780 Td (A chained parent) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let parent_field = pdf.reserve();
    let acroform = pdf.reserve();
    let link = pdf.reserve();
    let name = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Parent {link} \
         /Rect [72 700 272 724] /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{name}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(&parent_field, "<< /T (name) >>");
    pdf.set(&link, parent_field);
    pdf.set(
        &acroform,
        format!(
            "<< /Fields [{name}] /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv {helvetica} >> >> >>"
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// The same page whose form holds its one field through a `/Fields` entry that is a reference naming
/// a further reference. pdf-lib builds its field tree eagerly and reads every element with the
/// same one-step lookup, so the fill faults on the entry rather than leaving the field it names out
/// of a form it otherwise fills; so does this engine.
#[must_use]
pub fn pdf_fields_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 14 Tf 72 780 Td (A chained entry) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.reserve();
    let link = pdf.reserve();
    let name = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) \
         /Rect [72 700 272 724] /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{name}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(&link, name);
    pdf.set(
        &acroform,
        format!(
            "<< /Fields [{link}] /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv {helvetica} >> >> >>"
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// A form of two containers whose `/Kids` name each other, so the field tree has no end: the
/// pdf-lib's `getFields` recurses on a non-terminal field and dies with a stack overflow.
#[must_use]
pub fn pdf_field_kids_cycle() -> Vec<u8> {
    form_page_with("A form whose kid list returns to itself", |pdf, _page| {
        let first = pdf.reserve();
        let second = pdf.push(format!("<< /T (Q) /Kids [{first}] >>"));
        pdf.set(&first, format!("<< /T (P) /Kids [{second}] >>"));
        (Vec::new(), vec![first])
    })
}

/// A form whose one text field names itself as its `/Parent`: pdf-lib's `getFullyQualifiedName`
/// and its constructor's `ascend` both recurse on the link and die with a stack overflow.
#[must_use]
pub fn pdf_field_parent_cycle() -> Vec<u8> {
    form_page("A field whose parent returns to itself", |pdf, page| {
        let field = pdf.reserve();
        pdf.set(
            &field,
            format!(
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (P) /Parent {field} \
                 /Rect [72 700 272 724] /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
            ),
        );
        vec![field]
    })
}

/// One A4 page whose `/Resources` is stated as a reference that names a reference. pdf-lib
/// reads a page's resources with `lookupMaybe(PDFDict)`, which takes one step, finds a reference
/// and throws whenever an action adds a font or an image; so this engine must not follow it either.
#[must_use]
pub fn pdf_resources_by_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let link = pdf.reserve();
    let resources = pdf.reserve();
    pdf.set(&resources, format!("<< /Font << /F1 {font} >> >>"));
    pdf.set(&link, resources);
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources {link} /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// [`pdf_basic`] with an object past the model holding an annotation, and an object whose body does
/// not parse naming it: the object is given a number of this document's own, while the carried body
/// keeps the bytes it states — so its reference names nothing in the produced file, and the answer
/// says so.
#[must_use]
pub fn pdf_carried_reference_to_a_placed_object() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n5000000000 0 obj\n<< /Type /Annot /Rect [0 0 10 10] >>\nendobj\n\
          200 0 obj\n<< /Type /Annot /Rect 5000000000 0 R !! broken\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with an object past the model and a carried body naming object 201, which the file
/// does not hold and which is the number the walk would give the first object it places: the number a
/// placed object is given is one no reference in the file names, so the reference inside the carried
/// body keeps naming nothing.
#[must_use]
pub fn pdf_carried_reference_to_a_free_number() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n200 0 obj\n<< /Type /Annot !! broken /Rect 201 0 R\nendobj\n\
          5000000000 0 obj\nnull\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with an object naming one number past every object the file states, and nothing at
/// it: a number the engine gives a new object is one no reference the file states names, so the
/// reference keeps naming nothing.
#[must_use]
pub fn pdf_dangling_reference_above_the_objects() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(b"\n200 0 obj\n<< /Type /Annot /Rect 201 0 R >>\nendobj\n");
    pdf
}

/// [`pdf_basic`] with an object stated at number zero at a generation the format does not reserve:
/// pdf-lib keeps it and writes an index that names neither it nor the object after it, while
/// this engine leaves it out of a produced file a reader can follow, and says it did.
#[must_use]
pub fn pdf_object_at_number_zero() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(b"\n0 1 obj\nnull\nendobj\n");
    pdf
}

/// [`pdf_basic`] with one object number stated at two generations: an index states one entry per
/// number, so a produced file names one of the two bodies and the other is unreachable.
#[must_use]
pub fn pdf_two_generations_of_one_number() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(b"\n20 0 obj\nnull\nendobj\n20 1 obj\nnull\nendobj\n");
    pdf
}

/// [`pdf_basic`] with two object numbers longer than a `u64`: the container the first states is
/// expanded and discarded, so the second replaces nothing a produced file would hold.
#[must_use]
pub fn pdf_saturated_container_header() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n18446744073709551616 0 obj\n<< /Type /ObjStm /N 0 /First 0 /Length 0 >>\nstream\n\n\
          endstream\nendobj\n18446744073709551617 0 obj\nnull\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with a container that decodes and states a count past what its own bytes could hold:
/// pdf-lib's parser runs out of entries, keeps the container as the bytes it states, and places
/// nothing — the count the answer reports is the file's `/N`.
#[must_use]
pub fn pdf_container_count_past_its_bytes() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n900 0 obj\n<< /Type /ObjStm /N 4096 /First 12 /Length 12 >>\nstream\n910 0 911 5\nendstream\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with a container stating a fractional count and holding two objects. pdf-lib
/// counts `for (idx = 0; idx < 1.5; idx++)`, so it reads both entries; a count truncated to its whole
/// part would read one and drop the other with nothing to report.
#[must_use]
pub fn pdf_container_with_a_fractional_count() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n900 0 obj\n<< /Type /ObjStm /N 1.5 /First 12 /Length 22 >>\nstream\n910 0 911 5\n(one)(two)endstream\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with an object stated at number zero at the generation the walk's own markers state:
/// the model keys that pair like one past what it holds, so the object is given a number of the
/// document's own and nothing is lost.
#[must_use]
pub fn pdf_object_at_number_zero_at_the_marker_generation() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(b"\n0 65535 obj\n(zero-marker) endobj\n");
    pdf
}

/// [`pdf_basic`] with an object number longer than a `u64` and then a container at another such
/// number: the container is expanded and discarded, so the object the first header states is still in
/// the produced file and the answer reports nothing.
#[must_use]
pub fn pdf_container_after_a_saturated_object() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n18446744073709551616 0 obj\nnull\nendobj\n18446744073709551617 0 obj\n\
          << /Type /ObjStm /N 0 /First 0 /Length 0 >>\nstream\n\nendstream\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with a container stating a count no container could hold, behind a filter that does
/// not decode: both sides keep it as the bytes it states, and the count the answer reports is the
/// number the file states rather than one the engine counted.
#[must_use]
pub fn pdf_container_stating_an_absurd_count() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n900 0 obj\n<< /Type /ObjStm /N 9223372036854775807 /First 0 /Length 8 /Filter /NoSuchDecode >>\nstream\n901 0 902 3 \nendstream\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with a container that states no count: its `/N` is a name, so pdf-lib's
/// constructor cannot build it and both sides carry the container as the bytes it states, placing
/// nothing the entries name.
#[must_use]
pub fn pdf_container_without_a_count() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n900 0 obj\n<< /Type /ObjStm /N /Name /First 4 /Length 8 >>\nstream\n1 0 2 3 \nendstream\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with two object numbers longer than a `u64` that both hold an object: the second
/// replaces the first, and the answer reports the object the produced file does not hold.
#[must_use]
pub fn pdf_two_numbers_longer_than_a_u64() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n18446744073709551616 0 obj\nnull\nendobj\n\
          18446744073709551617 0 obj\nnull\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] with two object numbers past what a `u64` holds that pdf-lib keeps apart: a
/// run of digits is a double to it, and these two runs are two doubles, so it keys two objects and
/// keeps both bodies. Each body states a marker of its own, so a test can find each in the produced
/// bytes rather than trusting the count alone.
#[must_use]
pub fn pdf_two_numbers_keyed_apart() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n18446744073709551616 0 obj\n\
          << /Type /Annot /Rect [0 0 1 1] /NM (kept-apart-one) >>\nendobj\n\
          36893488147419103232 0 obj\n\
          << /Type /Annot /Rect [1 1 2 2] /NM (kept-apart-two) >>\nendobj\n",
    );
    pdf
}

/// One A4 page beside one object stream whose two entries state the two numbers pdf-lib keeps
/// apart, each naming a dictionary of its own. The walk keys a container's entries the way it keys an
/// object header, so both bodies must reach the produced file.
#[must_use]
pub fn pdf_container_naming_two_numbers_keyed_apart() -> Vec<u8> {
    pdf_container_naming(&["18446744073709551616", "36893488147419103232"])
}

/// The same container with both entries stating one number in two runs of digits: pdf-lib
/// rounds both to one double, so they are one object to it and one of the two bodies is dropped.
#[must_use]
pub fn pdf_container_naming_one_number_in_two_digit_runs() -> Vec<u8> {
    pdf_container_naming(&["18446744073709551616", "18446744073709551617"])
}

/// One A4 page beside one container whose two entries state `numbers`, each naming a dictionary of
/// its own: the header states every number beside the offset of its body in the container's data.
fn pdf_container_naming(numbers: &[&str; 2]) -> Vec<u8> {
    use std::fmt::Write as _;
    let bodies = [
        "<< /Type /Annot /Rect [0 0 1 1] /NM (in-container-one) >>",
        "<< /Type /Annot /Rect [1 1 2 2] /NM (in-container-two) >>",
    ];
    let mut header = String::new();
    let mut body = String::new();
    for (number, entry) in numbers.iter().zip(bodies) {
        write!(header, "{number} {} ", body.len()).expect("a string writes");
        body.push_str(entry);
    }
    let data = format!("{header}{body}");
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.stream(
        &format!("/Type /ObjStm /N 2 /First {}", header.len()),
        data.as_bytes(),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// [`pdf_basic`] with one number stated in two runs of digits that round to one double, the second
/// body one that does not parse: pdf-lib keeps one object at that number and the carried bytes
/// are what it holds, so the produced file no longer holds the body the first header stated.
#[must_use]
pub fn pdf_carried_body_replacing_a_number() -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(
        b"\n18446744073709551616 0 obj\n(NEEDLE)\nendobj\n\
          18446744073709551617 0 obj\n<< broken\nendobj\n",
    );
    pdf
}

/// [`pdf_basic`] naming the format's object-number ceiling in a reference, beside `count` objects
/// numbered past the model: placing them is the shape the search for a free number is measured on.
#[must_use]
pub fn pdf_many_objects_past_the_model(count: u32) -> Vec<u8> {
    let mut pdf = pdf_basic();
    pdf.extend_from_slice(b"\n200 0 obj\n<< /Type /Annot /Rect 4294967295 0 R >>\nendobj\n");
    for index in 0..count {
        pdf.extend_from_slice(
            format!(
                "\n{} 0 obj\nnull\nendobj\n",
                5_000_000_000_u64 + u64::from(index)
            )
            .as_bytes(),
        );
    }
    pdf
}

/// One A4 page whose page tree the catalog states in place rather than referencing: pdf-lib's
/// lookup reads the dictionary as the node itself and walks it, so the page is turned.
#[must_use]
pub fn pdf_pages_inline() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages << /Type /Pages /Kids [{page}] /Count 1 >> >>"
    ));
    pdf.finish(&catalog, "")
}

/// One A4 page whose page object is stated at a generation past the format's own range, and named the
/// same way: pdf-lib reads the number as it stands, while this engine holds the pair the file
/// states and gives the page a number of the document's own, with every reference to it following —
/// so the page is found and turned either way.
#[must_use]
pub fn pdf_generation_out_of_range() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    let number = page
        .split(' ')
        .next()
        .expect("a reference states a number")
        .to_string();
    String::from_utf8(pdf.finish(&catalog, ""))
        .expect("the builder writes ASCII")
        .replace(&format!("{number} 0 obj"), &format!("{number} 65536 obj"))
        .replace(&format!("{number} 0 R"), &format!("{number} 65536 R"))
        .into_bytes()
}

/// One A4 page under a chain of `depth` `/Pages` nodes, each naming the next as its only kid.
fn pdf_page_tree_chain(depth: usize) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let root = pdf.reserve();
    let mut current = page;
    for _ in 0..depth {
        current = pdf.push(format!("<< /Type /Pages /Kids [{current}] /Count 1 >>"));
    }
    pdf.set(
        &root,
        format!("<< /Type /Pages /Kids [{current}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {root} >>"));
    pdf.finish(&catalog, "")
}

/// [`pdf_basic`] whose page tree is a chain of two hundred `/Pages` nodes.
#[must_use]
pub fn pdf_page_tree_deep() -> Vec<u8> {
    pdf_page_tree_chain(200)
}

/// How deep [`pdf_page_tree_nested_thousands`] nests its `/Pages` nodes, one kid a node: a recursive
/// walk spends a frame per level here, past what a caller's stack holds.
pub const NESTED_THOUSANDS_CHAIN_DEPTH: usize = 4_000;

// The witness is one only while it is thousands of levels deep.
const _: () = assert!(NESTED_THOUSANDS_CHAIN_DEPTH > 1_000);

/// [`pdf_page_tree_deep`] with a chain of thousands of `/Pages` nodes: a page tree pdf-lib's
/// own walk takes down with a stack overflow, and the engine must answer.
#[must_use]
pub fn pdf_page_tree_nested_thousands() -> Vec<u8> {
    pdf_page_tree_chain(NESTED_THOUSANDS_CHAIN_DEPTH)
}

/// How deep the `/Nested` value of a page dictionary is stated: past the structure reader's own
/// nesting bound, which is 512 and private, so the depth is stated here rather than read.
const NESTED_PAST_THE_READERS_BOUND: usize = 600;

/// The dictionary of one A4 page that nests past the structure reader's bound: the reader declines
/// it, so nothing of it is delivered.
fn page_nested_past_the_readers_bound(pages: &str, font: &str, content: &str) -> String {
    let mut body = format!("<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} /Nested ");
    body.extend(std::iter::repeat_n('[', NESTED_PAST_THE_READERS_BOUND));
    body.extend(std::iter::repeat_n(']', NESTED_PAST_THE_READERS_BOUND));
    body.push_str(&format!(
        " /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
    ));
    body
}

/// One A4 page whose own dictionary holds a value nested past the structure reader's bound: the
/// reader declines the page, where pdf-lib parses it.
#[must_use]
pub fn pdf_page_object_nested_past_the_bound() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    // The page's own dictionary carries the nesting, so reading the page is what reaches it.
    pdf.set(
        &page,
        page_nested_past_the_readers_bound(&pages, &font, &content),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Three pages whose middle one nests past the structure reader's bound: the reader declines it, so
/// the text pass numbers the pages after it one lower than the tree does.
#[must_use]
pub fn pdf_page_tree_with_a_declined_page_between() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let pages = pdf.reserve();
    let first = pdf.reserve();
    let nested = pdf.reserve();
    let last = pdf.reserve();
    for (page, text) in [(&first, "First page text"), (&last, "Last page text")] {
        let font = pdf.push(PDF_FONT);
        let content = pdf.stream(
            "",
            format!("BT /F1 24 Tf 72 760 Td ({text}) Tj ET").as_bytes(),
        );
        pdf.set(
            page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
            ),
        );
    }
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Nested page text) Tj ET");
    pdf.set(
        &nested,
        page_nested_past_the_readers_bound(&pages, &font, &content),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{first} {nested} {last}] /Count 3 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page the reader delivers and two whose dictionaries nest past its bound: the report names
/// both declined pages.
#[must_use]
pub fn pdf_page_tree_declining_more_pages_than_it_delivers() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let pages = pdf.reserve();
    let delivered = pdf.reserve();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Delivered page text) Tj ET");
    pdf.set(
        &delivered,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let mut kids = vec![delivered];
    for _ in 0..2 {
        let nested = pdf.reserve();
        let font = pdf.push(PDF_FONT);
        let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Nested page text) Tj ET");
        pdf.set(
            &nested,
            page_nested_past_the_readers_bound(&pages, &font, &content),
        );
        kids.push(nested);
    }
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{}] /Count 3 >>", kids.join(" ")),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Two A4 pages whose tree names one node a hundred times, that node's own `/Count` a million: a
/// hostile page count that must not inflate the not-shown report past the pages the file delivers.
#[must_use]
pub fn pdf_page_tree_with_a_hostile_count() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    for _ in 0..2 {
        kids.push(pdf.push(format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        )));
    }
    let node = pdf.push(format!(
        "<< /Type /Pages /Kids [{}] /Count 1000000 >>",
        kids[0]
    ));
    let mut all = kids.clone();
    all.extend(std::iter::repeat_n(node, 100));
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{}] /Count 2 >>", all.join(" ")),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page whose picture is defined on its ancestor `/Pages` node, not on the page: its own
/// `/Resources` names only the font its text draws with, so the picture is delivered only by
/// carrying the inheritance the structure reader stopped carrying.
#[must_use]
pub fn pdf_page_with_inherited_image() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let image = pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Image /Width {PICTURE_WIDTH} /Height {PICTURE_HEIGHT} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8"
        ),
        &picture_samples(),
    );
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 780 Td (Page one text beside an inherited picture) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{page}] /Count 1 \
             /Resources << /Font << /F1 {font} >> /XObject << /Im1 {image} >> >> >>"
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page whose page tree names the page twice, with text long enough that the page needs no
/// raster: the reading keeps the text of both namings and reports the second as a page not shown.
#[must_use]
pub fn pdf_page_named_twice_with_text() -> Vec<u8> {
    page_named_twice(b"BT /F1 24 Tf 72 760 Td (Page one text, named twice) Tj ET")
}

/// One A4 page whose page tree names it twice, with text too short to be usable: both namings need a
/// raster, so the second naming is a page the reading keeps the text of and reports as not shown.
#[must_use]
pub fn pdf_page_named_twice_with_a_raster() -> Vec<u8> {
    page_named_twice(b"BT /F1 24 Tf 72 760 Td (Hi) Tj ET")
}

/// One A4 page the page tree names twice, drawing `content`.
fn page_named_twice(content: &[u8]) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", content);
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page} {page}] /Count 2 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Two A4 pages, the first stated inline in `/Kids` and the second by reference: the text pass knows
/// only the referenced one, so its page list and the tree's cannot be paired by object and the
/// reading says so instead of pairing a picture with a page number by position.
#[must_use]
pub fn pdf_page_dictionary_inline_beside_a_reference() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let inline_content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Inline page) Tj ET");
    let referenced = pdf.reserve();
    let referenced_content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Referenced page text) Tj ET");
    pdf.set(
        &referenced,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {referenced_content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [<< /Type /Page /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {inline_content} >> {referenced}] \
             /Count 2 >>"
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Two A4 pages, both stated inline under the same `/Pages` node: their dictionaries carry that
/// node's object number, so the two are claimed in the order the two lists state them and neither is
/// reported as a page the reader did not deliver.
#[must_use]
pub fn pdf_page_tree_with_two_inline_pages() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let first = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Hi) Tj ET");
    let second = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Ho) Tj ET");
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [\
             << /Type /Page /MediaBox {PDF_PAGE} /Resources << /Font << /F1 {font} >> >> \
             /Contents {first} >> \
             << /Type /Page /MediaBox {PDF_PAGE} /Resources << /Font << /F1 {font} >> >> \
             /Contents {second} >>] /Count 2 >>"
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page and a `/Kids` entry naming an object the file does not hold: the reader delivers
/// nothing for the second naming, and the reading reports it as a page not shown.
#[must_use]
pub fn pdf_page_tree_with_a_dangling_kid() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    // Object 99 is past every object the file holds: a reference to nothing.
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page} 99 0 R] /Count 2 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page and `/Kids` entries that are not pages: an object that is a number, which the tree
/// names twice, and a number stated inline. Neither reader counts either as a page, so nothing is
/// reported as not shown however often the tree names one.
#[must_use]
pub fn pdf_page_tree_with_a_kid_that_is_not_a_dictionary() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let number = pdf.push("42");
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page} {number} {number} 7] /Count 2 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page and an empty subtree named twice: a `/Pages` node that states no page, so the two
/// namings report none.
#[must_use]
pub fn pdf_page_tree_with_an_empty_subtree_named_twice() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Page one text) Tj ET");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    let empty = pdf.push("<< /Type /Pages /Kids [] /Count 0 >>");
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page} {empty} {empty}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// [`pdf_basic`] with an object nested past the depth the scan builds, which nothing reaches: the
/// object is kept as the bytes it states, as pdf-lib keeps one past its own stack.
#[must_use]
pub fn pdf_object_nested_past_the_bound() -> Vec<u8> {
    let mut pdf = pdf_basic();
    // Twice the bound, not one past it: pdf-lib's own parser gives up somewhere around the
    // bound, and where exactly is the stack rather than a number — measured, a value one
    // past it is parsed in one run and throws `Maximum call stack size exceeded` in another. A case
    // must answer the same way every run, so the object sits well past the point either side parses.
    let depth = crate::vocabulary::vocabulary().engine.object_depth_max * 2;
    pdf.extend_from_slice(b"\n200 0 obj\n");
    pdf.extend(std::iter::repeat_n(b'[', depth));
    pdf.extend(std::iter::repeat_n(b']', depth));
    pdf.extend_from_slice(b"\nendobj\n");
    pdf
}

/// [`pdf_basic`] whose first cross-reference entry starts with a digit and then states something
/// else: pdf-lib's own parse throws on it although the body is intact.
#[must_use]
pub fn pdf_damaged_index_syntax() -> Vec<u8> {
    let mut bytes = pdf_basic();
    let at = find(&bytes, b"0000000000 65535 f \n").expect("the free entry");
    bytes[at + 11..at + 16].copy_from_slice(b"zzzzz");
    bytes
}

/// Write one indirect object at the end of `pdf`, numbered by its own place in the file, and answer the
/// number it took: the objects a file writes are contiguous, so the number is never a caller's to
/// state. Records where it begins.
fn pdf_object(pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]) -> usize {
    offsets.push(pdf.len());
    write_object(pdf, offsets.len(), body);
    offsets.len()
}

/// Write the object numbered `number`: [`pdf_object`] numbers by place, and the index stream — which no
/// entry of its own table lists — states its own.
fn write_object(pdf: &mut Vec<u8>, number: usize, body: &[u8]) {
    pdf.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
    pdf.extend_from_slice(body);
    pdf.extend_from_slice(b"\nendobj\n");
}

/// Write the cross-reference stream a modern file ends with: a type-1 entry for each object in
/// `offsets`, a type-2 entry for each of `held` objects inside the container numbered `container`, and
/// one for the index stream itself, which is the last object the file states. `entries` is whatever
/// else the stream's dictionary states. Answers where the stream begins. The stream is not one of the
/// objects `offsets` lists, so its own offset is not recorded there.
fn pdf_index_stream(
    pdf: &mut Vec<u8>,
    offsets: &[usize],
    held: usize,
    container: usize,
    entries: &str,
) -> usize {
    let container = u32::try_from(container).expect("a small file");
    // The held objects take numbers the file never writes, so the index stream is numbered above
    // them and is the last number its own table states.
    let number = offsets.len() + held + 1;
    let size = number + 1;
    let mut table = vec![0_u8, 0, 0, 0, 0, 0xFF, 0xFF];
    for offset in offsets {
        table.push(1);
        table.extend_from_slice(&u32::try_from(*offset).expect("a small file").to_be_bytes());
        table.extend_from_slice(&[0, 0]);
    }
    for position in 0..held {
        table.push(2);
        table.extend_from_slice(&container.to_be_bytes());
        table.extend_from_slice(
            &u16::try_from(position)
                .expect("a handful of objects")
                .to_be_bytes(),
        );
    }
    let offset = pdf.len();
    table.push(1);
    table.extend_from_slice(&u32::try_from(offset).expect("a small file").to_be_bytes());
    table.extend_from_slice(&[0, 0]);
    // One entry per object the stream says the file has: the free head, the objects listed, the held
    // ones and the stream itself. A table of another length would describe a file this one is not.
    debug_assert_eq!(
        table.len(),
        size * 7,
        "the table states one entry per object"
    );
    let table = deflate_fixed(&table);
    let mut index_body = format!(
        "<< /Type /XRef /Size {size} /W [1 4 2]{entries} /Filter /FlateDecode /Length {} >>\n\
         stream\n",
        table.len()
    )
    .into_bytes();
    index_body.extend_from_slice(&table);
    index_body.extend_from_slice(b"\nendstream");
    write_object(pdf, number, &index_body);
    offset
}

/// Where `needle` first appears in `bytes`.
fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}

/// A zlib stream of one fixed-Huffman block, coding a run of three or more identical bytes as a
/// distance-1 match: the smallest encoder that lets a fixture state a container which decodes to far
/// more than the file that holds it. `flate2`'s own encoder chooses its blocks, so it cannot state this
/// one.
fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut writer = DeflateBits::default();
    // One final block with the fixed Huffman codes: BFINAL = 1, BTYPE = 01, least-significant first.
    writer.bits(1, 1);
    writer.bits(1, 2);
    let mut index = 0;
    while index < data.len() {
        let byte = data[index];
        let mut run = 1;
        while run < 258 && index + run < data.len() && data[index + run] == byte {
            run += 1;
        }
        if index > 0 && data[index - 1] == byte && run >= 3 {
            let length = u16::try_from(run).expect("a match is at most 258 bytes");
            let (symbol, extra, extra_bits) = length_code(length);
            fixed_symbol(&mut writer, symbol);
            writer.bits(extra, extra_bits);
            // Distance 1 is the fixed distance code 0, five bits, with no extra bits.
            writer.code(0, 5);
            index += run;
        } else {
            fixed_symbol(&mut writer, u16::from(byte));
            index += 1;
        }
    }
    // The end-of-block symbol.
    fixed_symbol(&mut writer, 256);
    writer.finish(&mut out);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Packs a deflate stream's bits into bytes, least-significant bit first.
#[derive(Default)]
struct DeflateBits {
    out: Vec<u8>,
    accumulator: u8,
    count: u8,
}

impl DeflateBits {
    /// Writes one bit.
    fn bit(&mut self, bit: u8) {
        self.accumulator |= (bit & 1) << self.count;
        self.count += 1;
        if self.count == 8 {
            self.out.push(self.accumulator);
            self.accumulator = 0;
            self.count = 0;
        }
    }

    /// Writes `count` bits of `value`, least-significant bit first: the extra bits of a length or a
    /// distance.
    fn bits(&mut self, value: u16, count: u8) {
        for index in 0..count {
            self.bit(u8::from(((value >> index) & 1) != 0));
        }
    }

    /// Writes a Huffman code, most-significant bit first.
    fn code(&mut self, code: u16, count: u8) {
        for index in (0..count).rev() {
            self.bit(u8::from(((code >> index) & 1) != 0));
        }
    }

    /// Appends the whole bytes written, zero-padding the last.
    fn finish(mut self, out: &mut Vec<u8>) {
        if self.count > 0 {
            self.out.push(self.accumulator);
        }
        out.extend_from_slice(&self.out);
    }
}

/// Writes one symbol of the fixed literal/length code.
fn fixed_symbol(writer: &mut DeflateBits, symbol: u16) {
    match symbol {
        0..=143 => writer.code(0x30 + symbol, 8),
        144..=255 => writer.code(0x190 + (symbol - 144), 9),
        256..=279 => writer.code(symbol - 256, 7),
        _ => writer.code(0xC0 + (symbol - 280), 8),
    }
}

/// The length code, extra-bit value and extra-bit count a match of `length` bytes states.
fn length_code(length: u16) -> (u16, u16, u8) {
    match length {
        3..=10 => (257 + (length - 3), 0, 0),
        11..=18 => (265 + (length - 11) / 2, (length - 11) % 2, 1),
        19..=34 => (269 + (length - 19) / 4, (length - 19) % 4, 2),
        35..=66 => (273 + (length - 35) / 8, (length - 35) % 8, 3),
        67..=130 => (277 + (length - 67) / 16, (length - 67) % 16, 4),
        131..=257 => (281 + (length - 131) / 32, (length - 131) % 32, 5),
        258 => (285, 0, 0),
        _ => unreachable!("a match is three to 258 bytes"),
    }
}

/// The checksum a zlib stream ends with.
fn adler32(data: &[u8]) -> u32 {
    let (mut low, mut high) = (1_u32, 0_u32);
    for &byte in data {
        low = (low + u32::from(byte)) % 65_521;
        high = (high + low) % 65_521;
    }
    high << 16 | low
}

/// One A4 page drawing a line and painting the sample picture through `Do` — the input the
/// reader's embedded-picture arm reads a raw `DeviceRGB` image out of.
#[must_use]
pub fn pdf_with_image() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let image = pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Image /Width {PICTURE_WIDTH} /Height {PICTURE_HEIGHT} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8"
        ),
        &picture_samples(),
    );
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 780 Td (Page one text beside a picture) Tj ET \
          q 80 0 0 40 72 700 cm /Im1 Do Q",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> /XObject << /Im1 {image} >> >> \
             /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page carrying an AcroForm with one field of each kind a fill can reach: a text field, a
/// checkbox, a radio group with two options and a dropdown. Each field is drawn as an annotation
/// on the page — the radio group through the two widgets it owns — so the reading names the page
/// every field sits on.
#[must_use]
pub fn pdf_form() -> Vec<u8> {
    form_document(false)
}

/// One A4 page whose AcroForm holds one text field and also names an XFA entry: the hybrid shape,
/// in which a viewer that prefers the packet draws the packet's own form rather than the field.
/// The packet is the Acrobat pair — a template and a datasets stream — and the catalog states
/// `/NeedsRendering`, as a hybrid file does.
#[must_use]
pub fn pdf_hybrid_form() -> Vec<u8> {
    hybrid_form(Hybrid::Indirect)
}

/// The hybrid shape whose `/AcroForm` is a dictionary written in the catalog rather than an object
/// of its own, so a fill drops the entry from the dictionary the catalog holds.
#[must_use]
pub fn pdf_hybrid_direct_form() -> Vec<u8> {
    hybrid_form(Hybrid::Direct)
}

/// The hybrid shape whose `/XFA` entry is `null`: the entry is there but names nothing, and the
/// pdf-lib leaves it in place.
#[must_use]
pub fn pdf_hybrid_null_form() -> Vec<u8> {
    hybrid_form(Hybrid::NullEntry)
}

/// Where a hybrid fixture writes its `/AcroForm`, and what its `/XFA` entry states.
enum Hybrid {
    /// An object of the catalog's own, naming the packet.
    Indirect,
    /// A dictionary written in the catalog, naming the packet.
    Direct,
    /// An object of the catalog's own, stating `null`.
    NullEntry,
}

fn hybrid_form(hybrid: Hybrid) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 14 Tf 72 780 Td (A hybrid form) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let template = pdf.stream(
        "",
        b"<?xml version=\"1.0\"?><xdp:xdp xmlns:xdp=\"http://ns.adobe.com/xdp/\">\
          <template><subform name=\"form1\"/></template></xdp:xdp>",
    );
    let datasets = pdf.stream(
        "",
        b"<?xml version=\"1.0\"?><xfa:datasets \
          xmlns:xfa=\"http://www.xfa.org/schema/xfa-data/1.0/\"><xfa:data/></xfa:datasets>",
    );
    let name = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
         /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{name}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let xfa = match hybrid {
        Hybrid::Indirect | Hybrid::Direct => {
            format!("[(template) {template} (datasets) {datasets}]")
        }
        Hybrid::NullEntry => "null".to_string(),
    };
    let body = format!(
        "<< /Fields [{name}] /DA (/Helv 0 Tf 0 g) \
         /DR << /Font << /Helv {helvetica} >> >> /XFA {xfa} >>"
    );
    let acroform = if matches!(hybrid, Hybrid::Direct) {
        body
    } else {
        pdf.push(body)
    };
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} /NeedsRendering true >>"
    ));
    pdf.finish(&catalog, "")
}

/// A form whose text field states a normal appearance that is a state dictionary rather than a
/// stream: it is regenerated when the field is filled, so the value is drawn.
#[must_use]
pub fn pdf_state_appearance_form() -> Vec<u8> {
    text_form_with("", "/Helv 0 Tf 0 g", true)
}

/// A form whose checkbox states a single normal appearance stream rather than a state dictionary:
/// it is regenerated into a dictionary when the box is set.
#[must_use]
pub fn pdf_stream_appearance_form() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 14 Tf 72 780 Td (A form whose checkbox states one appearance stream) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.reserve();
    let appearance = "/DA (/Helv 0 Tf 0 g)";
    let mark = pdf.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
        b"",
    );
    let agree = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /Rect [72 660 86 674] \
         /F 4 /P {page} {appearance} /V /Off /AS /Off /AP << /N {mark} >> >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{agree}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(
        &acroform,
        format!("<< /Fields [{agree}] {appearance} /DR << /Font << /Helv {helvetica} >> >> >>"),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// A PDF whose catalog names an `/AcroForm` that is not a dictionary: a document the format
/// forbids and pdf-lib refuses, for the failure side of the generated corpus.
#[must_use]
pub fn pdf_broken_form() -> Vec<u8> {
    form_document(true)
}

fn form_document(broken: bool) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 14 Tf 72 780 Td (A form with one field of each kind) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.reserve();
    // The default appearance every widget states: the font a filler draws its value with.
    let appearance = "/DA (/Helv 0 Tf 0 g)";
    // One appearance stream of a button: the mark a reader paints for the state, or nothing for
    // the state that shows the box empty.
    let on_state = |pdf: &mut PdfObjects, fill: &str| {
        pdf.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
            fill.as_bytes(),
        )
    };
    let text = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
         /F 4 /P {page} {appearance} >>"
    ));
    let checked = on_state(&mut pdf, "q 0 0 0 rg 4 4 6 6 re f Q");
    let unchecked = on_state(&mut pdf, "");
    let agree = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /Rect [72 660 86 674] \
         /F 4 /P {page} {appearance} /V /Off /AS /Off \
         /AP << /N << /Yes {checked} /Off {unchecked} >> >> >>"
    ));
    // A radio group is one field whose kids are the widgets it draws: each widget's `/AP` names
    // its own on-state, which is the option list a reader and a filler both read. The group is a
    // field alone — no `/Subtype`, no `/Rect` — so the page it sits on is its first widget's.
    let choice = pdf.reserve();
    let mut radio_widgets = Vec::new();
    for (name, y) in [("one", 620), ("two", 600)] {
        let on = on_state(&mut pdf, "q 0 0 0 rg 4 4 6 6 re f Q");
        let off = on_state(&mut pdf, "");
        let widget = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /Parent {choice} /Rect [72 {y} 86 {}] \
             /F 4 /P {page} /AS /Off /AP << /N << /{name} {on} /Off {off} >> >> >>",
            y + 14
        ));
        radio_widgets.push(widget);
    }
    pdf.set(
        &choice,
        format!(
            "<< /FT /Btn /Ff {} /T (choice) {appearance} /V /Off /Kids [{}] >>",
            1 << 15,
            radio_widgets.join(" ")
        ),
    );
    let colour = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff {} /T (colour) \
         /Rect [72 560 220 584] /F 4 /P {page} {appearance} \
         /Opt [(red) (green) (blue)] /V (red) /I [0] >>",
        1 << 17
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{text} {agree} {} {colour}] >>",
            radio_widgets.join(" ")
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(
        &acroform,
        format!(
            "<< /Fields [{text} {agree} {choice} {colour}] {appearance} \
             /DR << /Font << /Helv {helvetica} >> >> >>"
        ),
    );
    let acroform = if broken { "1".to_string() } else { acroform };
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// One A4 page carrying an AcroForm with an option list and a text field. The option list offers
/// two choices and holds one; selecting a value outside its list is the refusal this document is
/// the input for.
#[must_use]
pub fn pdf_option_form() -> Vec<u8> {
    form_page("A form with an option list", |pdf, page| {
        let note = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (note) /Rect [72 700 272 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        let fruit = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (fruit) /Rect [72 660 220 684] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /Opt [(apple) (pear)] /V (apple) /I [0] >>"
        ));
        vec![note, fruit]
    })
}

/// One A4 page carrying a text widget whose `/T` is absent: a field the form holds and no request can
/// address, because an empty name is never looked up and never listed.
#[must_use]
pub fn pdf_form_with_a_nameless_field() -> Vec<u8> {
    form_page("A form with a nameless field", |pdf, page| {
        vec![pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /Rect [72 700 272 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ))]
    })
}

/// One A4 page carrying an AcroForm whose option list offers no choice at all: filling it is the
/// refusal this document is the input for.
#[must_use]
pub fn pdf_empty_choice_form() -> Vec<u8> {
    form_page("A form with no choice", |pdf, page| {
        let note = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (note) /Rect [72 700 272 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        let fruit = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (fruit) /Rect [72 660 220 684] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        vec![note, fruit]
    })
}

/// One A4 page carrying an option list whose `/Opt` entries are `[value, display]` pairs: the
/// appearance lists each pair's display name rather than its value.
#[must_use]
pub fn pdf_paired_options_form() -> Vec<u8> {
    form_page("A form with paired options", |pdf, page| {
        let choice = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (choice) /Rect [72 660 220 684] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /Opt [[(one) (One)] [(two) (Two)]] >>"
        ));
        vec![choice]
    })
}

/// One A4 page whose option list states a pair with a number where the display name goes: reading
/// the options is pdf-lib's own failure.
#[must_use]
pub fn pdf_broken_pair_options_form() -> Vec<u8> {
    form_page("A form with a malformed option pair", |pdf, page| {
        let choice = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (choice) /Rect [72 660 220 684] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /Opt [[(one) 2 (Two)]] >>"
        ));
        vec![choice]
    })
}

/// One A4 page whose text widget states no `/Rect`: pdf-lib reads the widget's rectangle before it
/// lays the value out, so filling the field is its own failure.
#[must_use]
pub fn pdf_rectless_form() -> Vec<u8> {
    form_page(
        "A form with a widget that states no rectangle",
        |pdf, page| {
            let field = pdf.push(format!(
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /F 4 /P {page} \
             /DA (/Helv 0 Tf 0 g) >>"
            ));
            vec![field]
        },
    )
}

/// One A4 page carrying a checkbox whose `/V` names a state its `/AS` does not, beside a text
/// field: a flatten paints the state the field's own value names, so the box is drawn rather than
/// the empty state the widget shows. Only the crate's own test fills it.
#[must_use]
pub fn pdf_state_disagreement_form() -> Vec<u8> {
    form_page("A form whose box shows the wrong state", |pdf, page| {
        let on = pdf.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
            b"q 0 0 0 rg 4 4 6 6 re f Q",
        );
        let off = pdf.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
            b"",
        );
        let agree = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /Rect [72 660 86 674] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /V /Yes /AS /Off \
             /AP << /N << /Yes {on} /Off {off} >> >> >>"
        ));
        let name = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        vec![agree, name]
    })
}

/// One A4 page carrying a signature widget and a text field: a signature's appearance is never
/// regenerated, so flattening the form is a runtime failure — it reads the appearance of
/// every widget it paints, and this one states none.
#[must_use]
pub fn pdf_signature_form() -> Vec<u8> {
    form_page("A form with a signature field", |pdf, page| {
        let sign = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Sig /T (sign) /Rect [72 600 172 640] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        let name = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        vec![sign, name]
    })
}

/// One A4 page whose annotation list carries a field's own dictionary beside the widget it owns: the
/// pdf-lib removes the field's reference as well as each widget's, so a flattened page lists
/// neither.
#[must_use]
pub fn pdf_listed_field_form() -> Vec<u8> {
    form_page_with("A form whose field is also an annotation", |pdf, page| {
        let field = pdf.reserve();
        let widget = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /Parent {field} /Rect [72 700 272 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        pdf.set(&field, format!("<< /FT /Tx /T (name) /Kids [{widget}] >>"));
        (vec![field.clone(), widget], vec![field])
    })
}

/// One A4 page carrying a text widget whose `/P` names an object that is not a page: pdf-lib falls
/// back to the page whose annotations list the widget, so a flatten reaches the real page
/// rather than the object the widget names.
#[must_use]
pub fn pdf_misplaced_form() -> Vec<u8> {
    form_page("A form whose widget names no page", |pdf, _page| {
        let elsewhere = pdf.push("<< /Type /Nowhere >>".to_string());
        let name = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
             /F 4 /P {elsewhere} /DA (/Helv 0 Tf 0 g) >>"
        ));
        vec![name]
    })
}

/// One A4 page carrying one multi-line text widget: the wrapping a fill's appearance lays out.
#[must_use]
pub fn pdf_multiline_form() -> Vec<u8> {
    text_form("/Ff 4096", "/Helv 0 Tf 0 g")
}

/// The same widget stating its own 9-point appearance size: a fill draws at that size rather than
/// fitting one, so the value wraps where the stated size puts it.
#[must_use]
pub fn pdf_stated_size_form() -> Vec<u8> {
    text_form("/Ff 4096", "/Helv 9 Tf 0 g")
}

/// One A4 page carrying a text widget with `/MaxLen 3`: a longer value is pdf-lib's own failure
/// rather than a refusal.
#[must_use]
pub fn pdf_max_length_form() -> Vec<u8> {
    text_form("/MaxLen 3", "/Helv 0 Tf 0 g")
}

/// One A4 page carrying a combed text widget with `/MaxLen 5`: its appearance draws one character
/// per cell rather than the value as one line.
#[must_use]
pub fn pdf_combed_form() -> Vec<u8> {
    text_form("/Ff 16777216 /MaxLen 5", "/Helv 0 Tf 0 g")
}

/// One A4 page carrying a combed widget whose own value is wider than its `/MaxLen`, beside a
/// second field a request can fill: regenerating the combed appearance is a runtime
/// layout failure.
#[must_use]
pub fn pdf_combed_overflow_form() -> Vec<u8> {
    form_page("A form with an over-long combed value", |pdf, page| {
        let combed = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (combed) /Rect [72 700 172 760] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /Ff 16777216 /MaxLen 3 /V (abcd) >>"
        ));
        let other = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (other) /Rect [72 660 172 690] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        vec![combed, other]
    })
}

/// One A4 page carrying a button that states no rectangle and no appearance: regenerating its
/// appearance is a runtime failure, because the appearance provider reads the rectangle
/// before it draws the mark.
#[must_use]
pub fn pdf_rectless_button_form() -> Vec<u8> {
    form_page("A form whose button states no rectangle", |pdf, page| {
        let field = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /F 4 /P {page} \
             /DA (/Helv 0 Tf 0 g) /V /Off /AS /Off >>"
        ));
        vec![field]
    })
}

/// One A4 page carrying a button that states no rectangle but does carry a state dictionary, beside
/// a text field a request can fill: the button's appearance is not regenerated, so only the flatten's
/// own rectangle read is a runtime failure.
#[must_use]
pub fn pdf_rectless_flat_form() -> Vec<u8> {
    form_page("A form whose button states no rectangle", |pdf, page| {
        let on = pdf.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
            b"q 0 0 0 rg 4 4 6 6 re f Q",
        );
        let off = pdf.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
            b"",
        );
        let agree = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /F 4 /P {page} \
             /DA (/Helv 0 Tf 0 g) /V /Off /AS /Off /AP << /N << /Yes {on} /Off {off} >> >> >>"
        ));
        let name = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 172 724] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        vec![agree, name]
    })
}

/// One A4 page carrying a right-aligned text widget with a three-point border, a second widget
/// stating neither, and a right-aligned dropdown: the appearance box's inset and alignment are
/// visible in where the line sits. Only the crate's own test fills it, so it is not a writer case's
/// input.
#[must_use]
pub fn pdf_aligned_form() -> Vec<u8> {
    form_page("A form with an aligned field", |pdf, page| {
        let aligned = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 172 760] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /Q 2 /BS << /W 3 >> >>"
        ));
        let plain = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (plain) /Rect [72 660 172 720] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        // A choice field stating the same `/Q`: the dropdown provider ignores it.
        let choice = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff {} /T (choice) /Rect [72 600 172 650] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /Q 2 /Opt [(a) (b)] >>",
            1 << 17
        ));
        vec![aligned, plain, choice]
    })
}

/// One A4 page carrying a text field and a push button whose caption is drawn into the
/// button's own appearance on every fill.
#[must_use]
pub fn pdf_pushbutton_caption_form() -> Vec<u8> {
    form_page("A form with a captioned button", |pdf, page| {
        let name = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 172 730] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) >>"
        ));
        let button = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff {} /T (send) /Rect [72 650 172 680] \
             /F 4 /P {page} /DA (/Helv 0 Tf 0 g) /MK << /CA (Send) >> >>",
            1 << 16
        ));
        vec![name, button]
    })
}

/// One A4 page whose title is `title`, carrying the widgets `widgets` writes once the page's own
/// reference is known, each of them also the `/AcroForm` field it belongs to.
fn form_page(title: &str, widgets: impl FnOnce(&mut PdfObjects, &str) -> Vec<String>) -> Vec<u8> {
    form_page_with(title, |pdf, page| {
        let widgets = widgets(pdf, page);
        (widgets.clone(), widgets)
    })
}

/// The same page whose annotations and `/AcroForm` fields differ: a radio group's widgets sit on the
/// page while the group itself is the field.
fn form_page_with(
    title: &str,
    lists: impl FnOnce(&mut PdfObjects, &str) -> (Vec<String>, Vec<String>),
) -> Vec<u8> {
    form_page_entry(title, |pdf, page| {
        let (annots, fields) = lists(pdf, page);
        (annots, format!("[{}]", fields.join(" ")))
    })
}

/// The same page whose `/Fields` entry is `names` as it stands — the list `[a b]`, or the reference to
/// an array the closure registered — and whose annotations the closure writes.
fn form_page_entry(
    title: &str,
    names: impl FnOnce(&mut PdfObjects, &str) -> (Vec<String>, String),
) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        format!("BT /F1 14 Tf 72 780 Td ({title}) Tj ET").as_bytes(),
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.reserve();
    let (annots, names) = names(&mut pdf, &page);
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{}] >>",
            annots.join(" ")
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(
        &acroform,
        format!(
            "<< /Fields {names} /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv {helvetica} >> >> >>"
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// One A4 page carrying a text widget whose own entries are `flags` and whose `/DA` is `da`.
fn text_form(flags: &str, da: &str) -> Vec<u8> {
    text_form_with(flags, da, false)
}

/// One A4 page carrying a text widget whose own entries are `flags` and whose `/DA` is `da`; a
/// widget whose normal appearance is a state dictionary rather than a stream is one that is
/// regenerated when the field is filled.
fn text_form_with(flags: &str, da: &str, state_appearance: bool) -> Vec<u8> {
    form_page("A form with one text field", |pdf, page| {
        let normal = if state_appearance {
            let empty = pdf.stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 100 60] /Resources << >>",
                b"",
            );
            format!("/AP << /N << /Off {empty} >> >>")
        } else {
            String::new()
        };
        let field = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 172 760] \
             /F 4 /P {page} /DA ({da}) {flags} {normal} >>"
        ));
        vec![field]
    })
}

/// One A4 page carrying a radio group whose `/Opt` states `options` and whose two widgets declare
/// the on-states `0` and `1`: an export value names an option, and the state a widget shows is the
/// on-state at the same index.
#[must_use]
pub fn pdf_radio_options_form() -> Vec<u8> {
    radio_form("(One) (Two)")
}

/// The same radio group with one more export value than it has on-states: the fill refuses
/// the option that outruns them.
#[must_use]
pub fn pdf_radio_outrun_form() -> Vec<u8> {
    radio_form("(One) (Two) (Three)")
}

/// The same radio group whose `/Opt` entries are `[value, display]` pairs: the
/// export-value reader takes only top-level strings, so the group offers no option to select.
#[must_use]
pub fn pdf_paired_radio_form() -> Vec<u8> {
    radio_form("[(one) (One)] [(two) (Two)]")
}

fn radio_form(options: &str) -> Vec<u8> {
    form_page_with("A form with a radio group", |pdf, page| {
        let appearance = "/DA (/Helv 0 Tf 0 g)";
        let field = pdf.reserve();
        let mut widgets = Vec::new();
        for (index, y) in [700, 680].into_iter().enumerate() {
            let on = pdf.stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
                b"q 0 0 0 rg 4 4 6 6 re f Q",
            );
            let off = pdf.stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
                b"",
            );
            widgets.push(pdf.push(format!(
                "<< /Type /Annot /Subtype /Widget /Parent {field} /Rect [72 {y} 86 {}] \
                 /F 4 /P {page} {appearance} /AS /Off \
                 /AP << /N << /{index} {on} /Off {off} >> >> >>",
                y + 14
            )));
        }
        pdf.set(
            &field,
            format!(
                "<< /FT /Btn /Ff {} /T (choice) {appearance} /V /Off /Opt [{options}] \
                 /Kids [{}] >>",
                1 << 15,
                widgets.join(" ")
            ),
        );
        (widgets, vec![field])
    })
}

/// One A4 page drawing a line and carrying a `/Text` annotation whose `/Contents` is `A note` and
/// a `/FileAttachment` annotation holding a file — the input the annotation list is read from and
/// the input the reading's unshown report is recorded on.
#[must_use]
pub fn pdf_annotated() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (Page one text with a note on it) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let annot = pdf.push(format!(
        "<< /Type /Annot /Subtype /Text /Rect [72 700 92 720] /Contents (A note) /P {page} >>"
    ));
    let attachment = pdf.push(format!(
        "<< /Type /Annot /Subtype /FileAttachment /Rect [120 700 140 720] \
         /Contents (An attached file) /FS << /Type /Filespec /F (notes.txt) >> /P {page} >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{annot} {attachment}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A one-page PDF whose content stream gives text and then fails the text reader part-way: the
/// reading keeps the text and names the page as partly read.
#[must_use]
pub fn pdf_partial_text() -> Vec<u8> {
    single_page_pdf(
        &format!("/MediaBox {PDF_PAGE}"),
        b"BT /F1 24 Tf 72 700 Td (Kept page text long enough) Tj ET \
          BT /F1 24 Tf 72 600 Td 42 Tj ET",
    )
}

/// A one-page PDF whose page states no `/MediaBox`: the text reader loses the page, so the reading
/// reports the loss rather than a page with no text.
#[must_use]
pub fn pdf_text_lost() -> Vec<u8> {
    single_page_pdf("", b"BT /F1 24 Tf 72 700 Td (Page text long enough) Tj ET")
}

/// A one-page PDF whose composite font states one character no face maps: the reading rasterises
/// the page and draws the missing-glyph box for it.
#[must_use]
pub fn pdf_undrawn_character() -> Vec<u8> {
    pdf_codes_sharing_one_glyph(&[1], &[Some("\u{10FFFE}")])
}

/// One page drawing `content` with Helvetica, under the page attributes `attrs`.
fn single_page_pdf(attrs: &str, content: &[u8]) -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", content);
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} {attrs} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// [`pdf_basic`] cut off in the middle of its page tree: a file by its magic bytes alone, which
/// no parser can open — the unreadable arm's input.
#[must_use]
pub fn pdf_truncated() -> Vec<u8> {
    let whole = pdf_basic();
    let page_tree = whole
        .windows(b"/Type /Pages".len())
        .position(|window| window == b"/Type /Pages")
        .expect("the builder writes a page tree");
    whole[..page_tree + 20].to_vec()
}

// ── pdf: the deeper reading surface ─────────────────────────────────────────────────────────

/// One page's text drawn with Helvetica at `size` points, each line of `lines` moved down by the
/// leading.
fn pdf_text_lines(lines: &[String], size: u32) -> Vec<u8> {
    let mut content = format!("BT /F1 {size} Tf 40 800 Td");
    for line in lines {
        content.push_str(&format!(" ({line}) Tj 0 -{} Td", size + 2));
    }
    content.push_str(" ET");
    content.into_bytes()
}

/// A one-page PDF whose text layer is longer than the caller's inline bound.
#[must_use]
pub fn pdf_long_text() -> Vec<u8> {
    let line = "The quick brown fox jumps over the lazy dog, and the page keeps going. ".repeat(3);
    let line = &line[..200];
    let lines: Vec<String> = (0..60).map(|index| format!("{index:02} {line}")).collect();
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), &pdf_text_lines(&lines, 8))
}

/// A one-page PDF whose text layer is longer than the order reconstruction's buffer: two columns of
/// dense print, stated row by row, so a page that was reordered would deliver each column whole. A
/// page past the buffer keeps the order its content stream states, with every draw of it.
#[must_use]
pub fn pdf_page_past_the_order_buffer() -> Vec<u8> {
    const ROWS: u32 = 250;
    // Three-point print, five words a line, every line inside the page: 2 × 250 lines of about 150
    // characters, so the page would read column by column but for outgrowing the buffer.
    let mut content = String::from("BT /F1 3 Tf ");
    for row in 0..ROWS {
        let y = 780 - row * 3;
        let pad = "z".repeat(40 - (row % 3) as usize * 4);
        for (x, prefix) in [(40, 'L'), (320, 'R')] {
            let line = format!("{prefix}{row:03} {pad} {pad} {pad} {pad}");
            content.push_str(&pdf_placed_line(x, y, &line));
        }
    }
    content.push_str("ET");
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), content.as_bytes())
}

/// A two-column page whose text pass fails part-way: six lines of each column are drawn row by row,
/// and then a `Tj` the reader cannot follow. A page that failed part-way is not reordered, so the
/// text it produced is delivered in the order its content stream states it.
#[must_use]
pub fn pdf_partial_two_columns() -> Vec<u8> {
    let mut content = String::from("BT /F1 10 Tf ");
    for line in 1..=6 {
        let y = 720 - line * 14;
        content.push_str(&pdf_placed_line(
            72,
            y,
            &format!("the left column reads line {line} of its measure"),
        ));
        content.push_str(&pdf_placed_line(
            332,
            y,
            &format!("the right column reads line {line} of its measure"),
        ));
    }
    content.push_str("ET BT /F1 10 Tf 72 600 Td 42 Tj ET");
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), content.as_bytes())
}

/// One line of text placed at `(x, y)` and drawn, inside a text object the caller opens.
fn pdf_placed_line(x: u32, y: u32, text: &str) -> String {
    format!("1 0 0 1 {x} {y} Tm ({text}) Tj ")
}

/// A two-column page: a full-width title, six lines in each column, a full-width note under them,
/// and the third line of the left column drawn a second time in the same place.
///
/// The content stream states the page row by row — both columns' lines in turn — so its own order
/// interleaves the columns. A person reads the title, then the left column down, then the right
/// column, then the note, and reads the line drawn twice once.
#[must_use]
pub fn pdf_two_columns() -> Vec<u8> {
    single_page_pdf(
        &format!("/MediaBox {PDF_PAGE}"),
        two_column_content(LineMarking::None).as_bytes(),
    )
}

/// The two columns of ragged prose the two-column fixtures draw, left column first, each line's
/// words in the order the page states them. Both columns are ragged, as an ordinary converter sets
/// them: each line stops where its own words end, so the gutter is measured past the longest of them
/// rather than past where their ink thins out.
const TWO_COLUMN_LINES: [&[&str]; 2] = [
    &[
        "the left column reads line 1",
        "the left column reads line 2 of its measure",
        "the left column reads line 3 of its own measure",
        "the left column reads line 4",
        "the left column reads line 5 of it",
        "the left column reads line 6 now",
    ],
    &[
        "the right column reads line 1 of its measure",
        "the right column reads line 2",
        "the right column reads line 3 of the measure",
        "the right column reads line 4 of it",
        "the right column reads line 5",
        "the right column reads line 6 of its measure",
    ],
];

/// A title running the width of the page above both columns, and a note running it below them: both
/// are lines of the whole text block, not of either column.
const TWO_COLUMN_TITLE: &str = concat!(
    "This title runs across the whole width of the page above both of its columns and ",
    "over their gutter"
);
const TWO_COLUMN_NOTE: &str = concat!(
    "A note below both columns runs the whole width of the page as well as over the ",
    "gutter between them"
);

/// A page number under both columns, left-aligned so it fits the left column's own bound: a person
/// reads it after the columns, not between the left column's last line and the right column's first.
const TWO_COLUMN_FOOTER: &str = "page 7";

/// The lines [`pdf_two_columns`] draws, in the order its content stream states them. The left
/// column's fourth line stands a paragraph's distance below its third, so the page states a
/// paragraph break as well as its columns.
fn two_column_lines() -> Vec<(u32, u32, String)> {
    let mut lines = vec![(72, 760, TWO_COLUMN_TITLE.to_owned())];
    for (line, (left, right)) in TWO_COLUMN_LINES[0]
        .iter()
        .zip(TWO_COLUMN_LINES[1].iter())
        .enumerate()
    {
        let y = 720 - u32::try_from(line + 1).expect("six lines") * 14;
        let gap = if line >= 3 { 8 } else { 0 };
        lines.push((72, y - gap, (*left).to_owned()));
        lines.push((332, y, (*right).to_owned()));
    }
    // The same words drawn again at the same place: a converter's second copy of one line.
    lines.push((72, 720 - 3 * 14, TWO_COLUMN_LINES[0][2].to_owned()));
    lines.push((72, 620, TWO_COLUMN_NOTE.to_owned()));
    lines.push((72, 570, TWO_COLUMN_FOOTER.to_owned()));
    lines
}

/// Whether a two-column page's lines are marked-content sections, which is what a structure tree
/// names.
#[derive(Clone, Copy)]
enum LineMarking {
    None,
    PerLine,
}

/// The page's content stream. With [`LineMarking::PerLine`], each line is its own marked-content
/// section, which is what a structure tree's element names.
fn two_column_content(marking: LineMarking) -> String {
    let mut content = String::new();
    for (index, (x, y, text)) in two_column_lines().into_iter().enumerate() {
        if matches!(marking, LineMarking::PerLine) {
            content.push_str(&format!("/P <</MCID {index}>> BDC BT /F1 10 Tf "));
            content.push_str(&pdf_placed_line(x, y, &text));
            content.push_str("ET EMC ");
        } else {
            if index == 0 {
                content.push_str("BT /F1 10 Tf ");
            }
            content.push_str(&pdf_placed_line(x, y, &text));
        }
    }
    if matches!(marking, LineMarking::None) {
        content.push_str("ET");
    }
    content
}

/// The same page as [`pdf_two_columns`], in a document that states its own reading order: every
/// line is a marked-content section and a structure tree names them all, in the interleaved order
/// the content stream draws them. The engine does not read the tree, so this page is read column by
/// column like [`pdf_two_columns`], which is the declared divergence its corpus reading pins.
#[must_use]
pub fn pdf_tagged_two_columns() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", two_column_content(LineMarking::PerLine).as_bytes());
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let elements: Vec<String> = (0..two_column_lines().len())
        .map(|_| pdf.reserve())
        .collect();
    let root = pdf.push(format!(
        "<< /Type /StructTreeRoot /K [{}] >>",
        elements.join(" ")
    ));
    for (mcid, element) in elements.iter().enumerate() {
        pdf.set(
            element,
            format!("<< /Type /StructElem /S /P /Pg {page} /K {mcid} >>"),
        );
    }
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} /StructParents 0 \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /StructTreeRoot {root} /MarkInfo << /Marked true >> >>"
    ));
    pdf.finish(&catalog, "")
}

/// A page whose only text is one short line drawn twice in the same place: fewer characters than a
/// page's text floor once the duplicate is delivered once, and more before it.
#[must_use]
pub fn pdf_duplicate_draw() -> Vec<u8> {
    // Both copies open with the space before the line, which is how a converter states a repeated
    // draw: the string's own whitespace belongs to the string, so the second copy is a draw of its
    // own and is dropped whole.
    let mut content = String::from("BT /F1 10 Tf ");
    for _ in 0..2 {
        content.push_str(&pdf_placed_line(72, 700, " Short text."));
    }
    content.push_str("ET");
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), content.as_bytes())
}

/// Two columns of short cells: a table a person reads row by row, though its cells also stand in
/// two columns.
#[must_use]
pub fn pdf_two_column_table() -> Vec<u8> {
    let mut content = String::from("BT /F1 10 Tf ");
    for row in 1..=10 {
        let y = 720 - row * 14;
        content.push_str(&pdf_placed_line(72, y, &format!("Item {row}")));
        content.push_str(&pdf_placed_line(332, y, &format!("{row}2.00")));
    }
    content.push_str("ET");
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), content.as_bytes())
}

/// Two columns of cells that hold sentences, with a rule between each pair of rows: a table a
/// person reads row by row, though its cells also stand in two columns. Without the rules the same
/// page is read as two columns of prose, which is what the rules say it is not.
#[must_use]
pub fn pdf_ruled_two_column_table() -> Vec<u8> {
    let mut content = String::from("BT /F1 10 Tf ");
    for line in 1..=6 {
        let y = 720 - line * 14;
        content.push_str(&pdf_placed_line(
            72,
            y,
            &format!("the left column reads line {line} of its measure"),
        ));
        content.push_str(&pdf_placed_line(
            332,
            y,
            &format!("the right column reads line {line} of its measure"),
        ));
    }
    content.push_str("ET 0 0 0 RG 0.5 w ");
    for line in 1..6 {
        let y = 720 - line * 14 - 7;
        content.push_str(&format!("72 {y} m 372 {y} l S "));
    }
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), content.as_bytes())
}

/// The lines [`pdf_rotated_two_columns`] draws, in display coordinates: the same shape as
/// [`two_column_lines`], on a page its quarter turn makes wider than it is tall.
fn rotated_two_column_lines() -> Vec<(u32, u32, String)> {
    let mut lines = vec![(72, 60, TWO_COLUMN_TITLE.to_owned())];
    for (line, (left, right)) in TWO_COLUMN_LINES[0]
        .iter()
        .zip(TWO_COLUMN_LINES[1].iter())
        .enumerate()
    {
        let y = 100 + u32::try_from(line + 1).expect("six lines") * 14;
        lines.push((72, y, (*left).to_owned()));
        lines.push((372, y, (*right).to_owned()));
    }
    lines.push((72, 240, TWO_COLUMN_NOTE.to_owned()));
    lines
}

/// Two columns of prose under an abstract that runs over their gutter for four lines, and over a
/// three-line footnote below them: a page a person still reads abstract, then the left column, then
/// the right, then the footnote, whatever runs across the gutter in between. Its content stream
/// states the page row by row, so its own order interleaves the columns.
#[must_use]
pub fn pdf_two_columns_with_abstract() -> Vec<u8> {
    let mut content = String::from("BT /F1 10 Tf ");
    for line in 0..4 {
        let y = 780 - line * 14;
        content.push_str(&pdf_placed_line(
            72,
            y,
            "This abstract runs across the whole width of the page above both of its columns and \
             their gutters",
        ));
    }
    for (line, (left, right)) in TWO_COLUMN_LINES[0]
        .iter()
        .zip(TWO_COLUMN_LINES[1].iter())
        .enumerate()
    {
        let y = 720 - u32::try_from(line + 1).expect("six lines") * 14;
        content.push_str(&pdf_placed_line(72, y, left));
        content.push_str(&pdf_placed_line(332, y, right));
    }
    for line in 0..3 {
        let y = 600 - line * 14;
        content.push_str(&pdf_placed_line(
            72,
            y,
            "A footnote under both columns runs the whole width of the page as well as over the \
             gutter between them",
        ));
    }
    content.push_str("ET");
    single_page_pdf(&format!("/MediaBox {PDF_PAGE}"), content.as_bytes())
}

/// A two-column page written right to left: its words are Hebrew letters, drawn from each column's
/// right edge leftwards, and a person reads its right-hand column first. Its content stream states
/// the page row by row, so its own order interleaves the columns.
#[must_use]
pub fn pdf_right_to_left_two_columns() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    // Six codes name six Hebrew letters, three for each column, so the page's text is right-to-left
    // text and where a column is delivered is readable from the text alone.
    let mut map =
        String::from("begincmap\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
    map.push_str("7 beginbfchar\n");
    for code in 1..=6_u32 {
        let _ = writeln!(map, "<{code:04X}> <{:04X}>", 0x05D0 + code - 1);
    }
    map.push_str("<0020> <0020>\nendbfchar\nendcmap");
    let to_unicode = pdf.stream("", map.as_bytes());
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /NotoSansHebrew-Regular /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /NotoSansHebrew-Regular /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {to_unicode} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /NotoSansHebrew-Regular /Flags 4 \
         /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 \
         /StemV 80 >>",
    );
    // Five words a column and line, each three letters and the space after it: a column's lines
    // hold the words a column of prose holds, and the words run right to left across them.
    let mut content = String::from("BT /F1 8 Tf ");
    for line in 1..=6 {
        let y = 720 - line * 14;
        for (column, word) in [(72, "<0001000200030020>"), (292, "<0004000500060020>")] {
            for place in 0..5 {
                let x = column + 128 - place * 32;
                content.push_str(&format!("1 0 0 1 {x} {y} Tm {word} Tj "));
            }
        }
    }
    content.push_str("ET");
    let content = pdf.stream("", content.as_bytes());
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A two-column page turned a quarter clockwise for display: its text is drawn sideways in the
/// page's own coordinates, so a person sees it upright and the page's picture is drawn that way
/// too. The content stream states the page row by row, so its own order interleaves the columns.
#[must_use]
pub fn pdf_rotated_two_columns() -> Vec<u8> {
    let mut content = String::from("BT /F1 10 Tf ");
    for (x, y, text) in rotated_two_column_lines() {
        // A quarter turn puts the page's own x axis on the display's y axis, so a line that runs
        // right for a person runs up the page, and the anchor is the display point transposed.
        content.push_str(&format!("0 1 -1 0 {y} {x} Tm ({text}) Tj "));
    }
    content.push_str("ET");
    single_page_pdf(
        &format!("/MediaBox {PDF_PAGE} /Rotate 90"),
        content.as_bytes(),
    )
}

/// A two-column page turned a quarter anticlockwise for display: its text is drawn sideways in the
/// page's own coordinates, so a person sees it upright and the page's picture is drawn that way
/// too. The content stream states the page row by row, so its own order interleaves the columns.
#[must_use]
pub fn pdf_three_quarter_turned_two_columns() -> Vec<u8> {
    // A three-quarter turn puts the display's x axis on the page's own -y axis, so a line that runs
    // right for a person runs down the page, and the anchor is the display point turned.
    const WIDTH: f64 = 595.28;
    const HEIGHT: f64 = 841.89;
    let mut content = String::from("BT /F1 10 Tf ");
    for (x, y, text) in rotated_two_column_lines() {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a fixture line starts well inside a page of this size"
        )]
        let (left, top) = (
            (WIDTH - f64::from(y)) as u32,
            (HEIGHT - f64::from(x)) as u32,
        );
        content.push_str(&format!("0 -1 1 0 {left} {top} Tm ({text}) Tj "));
    }
    content.push_str("ET");
    single_page_pdf(
        &format!("/MediaBox {PDF_PAGE} /Rotate 270"),
        content.as_bytes(),
    )
}

/// A two-column page turned half round: its text is drawn upside down in the page's own
/// coordinates, so a person sees it upright. The content stream states the page row by row.
#[must_use]
pub fn pdf_half_turned_two_columns() -> Vec<u8> {
    // A half turn mirrors both axes, so a point that stands at `(x, y)` on the page a person sees
    // is drawn at `(WIDTH - x, HEIGHT - y)` in the page's own coordinates, running left.
    const WIDTH: f64 = 595.28;
    const HEIGHT: f64 = 841.89;
    let mut content = String::from("BT /F1 10 Tf ");
    for (x, y, text) in two_column_lines() {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a fixture line starts well inside a page of this size"
        )]
        let (left, top) = (
            (WIDTH - f64::from(x)) as u32,
            (HEIGHT - f64::from(y)) as u32,
        );
        content.push_str(&format!("-1 0 0 -1 {left} {top} Tm ({text}) Tj "));
    }
    content.push_str("ET");
    single_page_pdf(
        &format!("/MediaBox {PDF_PAGE} /Rotate 180"),
        content.as_bytes(),
    )
}

/// The largest payload a JPEG comment segment can carry: its two-byte length counts itself too.
const JPEG_COMMENT_MAX: usize = u16::MAX as usize - 2;

/// A 1200×1200 RGB JPEG of a deterministic pattern, padded with comment segments to just over
/// the comparison's per-image decode limit: a picture large enough to exercise a comparison that must record
/// a digest rather than replace a big picture with a marker. Comment segments are legal JPEG, and
/// every decoder skips them.
#[must_use]
pub fn large_jpeg() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut samples = Vec::with_capacity(1200 * 1200 * 3);
    for y in 0..1200u32 {
        for x in 0..1200u32 {
            samples.push(((x * 7 + y * 13) % 256) as u8);
            samples.push(((x * 11 + y * 3) % 256) as u8);
            samples.push(((x + y * 17) % 256) as u8);
        }
    }
    let mut base = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut base, 80)
        .write_image(&samples, 1200, 1200, image::ExtendedColorType::Rgb8)
        .expect("a 1200x1200 RGB picture is a JPEG the encoder accepts");
    const TARGET: usize = 64 * 1024 * 1024 + 1;
    let mut padded = Vec::with_capacity(TARGET + JPEG_COMMENT_MAX);
    padded.extend_from_slice(&base[..2]); // the start-of-image marker
    let mut size = base.len();
    while size < TARGET {
        let payload = (TARGET - size).min(JPEG_COMMENT_MAX);
        padded.extend_from_slice(&[0xFF, 0xFE]);
        padded.extend_from_slice(
            &u16::try_from(payload + 2)
                .expect("a comment segment fits its two-byte length")
                .to_be_bytes(),
        );
        padded.resize(padded.len() + payload, b' ');
        size += 4 + payload;
    }
    padded.extend_from_slice(&base[2..]);
    padded
}

/// A one-page PDF painting one JPEG past the comparison's per-image decode limit through `Do`.
#[must_use]
pub fn pdf_large_image() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1200 /Height 1200 \
         /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode",
        &large_jpeg(),
    );
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 780 Td (A page beside a large picture) Tj ET \
          q 400 0 0 400 72 300 cm /Im1 Do Q",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> /XObject << /Im1 {image} >> >> \
             /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A zlib stream of `len` zero bytes in stored blocks: valid `FlateDecode` data whose compressed
/// size is its input size plus the block headers.
fn zlib_stored_zeros(len: usize) -> Vec<u8> {
    let blocks = len.div_ceil(65_535);
    let mut out = Vec::with_capacity(len + blocks * 5 + 6);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut remaining = len;
    while remaining > 0 {
        let block = remaining.min(65_535);
        out.push(u8::from(block == remaining));
        let length = u16::try_from(block).expect("a stored block holds at most 65535 bytes");
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.resize(out.len() + block, 0);
        remaining -= block;
    }
    // Adler-32 of `len` zero bytes: A stays 1, B counts the bytes.
    let adler = (((len % 65_521) as u32) << 16) | 1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

/// One page and one unreferenced stream, sized just over the caller's `file_max_bytes` and no
/// larger, so the reading's lack of an input-size gate is exercised rather than assumed.
#[must_use]
pub fn pdf_over_fifty_megabytes() -> Vec<u8> {
    const TARGET: usize = 52_428_801;
    let build = |pad: usize| {
        let mut pdf = PdfObjects::default();
        let font = pdf.push(PDF_FONT);
        let content = pdf.stream(
            "",
            b"BT /F1 24 Tf 72 700 Td (A file just over the caller's size gate) Tj ET",
        );
        pdf.stream("/Filter /FlateDecode", &zlib_stored_zeros(pad));
        let pages = pdf.reserve();
        let page = pdf.reserve();
        pdf.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
            ),
        );
        pdf.set(
            &pages,
            format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
        );
        let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
        pdf.finish(&catalog, "")
    };
    let mut pad = TARGET - build(0).len();
    let mut out = build(pad);
    for _ in 0..4 {
        if out.len() == TARGET {
            break;
        }
        let difference = TARGET as i64 - out.len() as i64;
        pad = usize::try_from(pad as i64 + difference).expect("the padding stays positive");
        out = build(pad);
    }
    out
}

/// A one-page PDF whose trailer carries a standard-security-handler `/Encrypt` dictionary the
/// empty user password does not open.
#[must_use]
pub fn pdf_encrypted() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 18 Tf 72 760 Td (A secret page) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    let encrypt = pdf.push(ENCRYPTION_DICTIONARY);
    pdf.finish(
        &catalog,
        &format!(
            " /Encrypt {encrypt} /ID [<00112233445566778899aabbccddeeff> <00112233445566778899aabbccddeeff>]"
        ),
    )
}

/// A one-page PDF with an AcroForm holding one field of every kind, a field of every shape the
/// reading annotates, more options than it lists and more fields than it reads.
#[must_use]
pub fn pdf_rich_form() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let helvetica = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 14 Tf 72 780 Td (A form with every kind of field) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.reserve();
    let appearance = "/DA (/Helv 0 Tf 0 g)";
    let on_state = |pdf: &mut PdfObjects, fill: &str| {
        pdf.stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 14 14] /Resources << >>",
            fill.as_bytes(),
        )
    };
    let text = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [72 700 272 724] \
         /F 4 /P {page} {appearance} /V (Ada) >>"
    ));
    let checked = on_state(&mut pdf, "q 0 0 0 rg 4 4 6 6 re f Q");
    let unchecked = on_state(&mut pdf, "");
    let agree = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /Rect [72 660 86 674] \
         /F 4 /P {page} {appearance} /V /Yes /AS /Yes \
         /AP << /N << /Yes {checked} /Off {unchecked} >> >> >>"
    ));
    let multi = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (multi) /Rect [100 660 114 674] \
         /F 4 /P {page} {appearance} /V /A /AS /A \
         /AP << /N << /A {checked} /B {checked} /Off {unchecked} >> >> >>"
    ));
    let pending = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (pending) /Rect [128 660 142 674] \
         /F 4 /P {page} {appearance} /V /Off /AS /Off \
         /AP << /N << /Yes {checked} /Off {unchecked} >> >> >>"
    ));
    let choice = pdf.reserve();
    let mut radio_widgets = Vec::new();
    for (name, y) in [("one", 620), ("two", 600)] {
        let on = on_state(&mut pdf, "q 0 0 0 rg 4 4 6 6 re f Q");
        let off = on_state(&mut pdf, "");
        let state = if name == "one" { "one" } else { "Off" };
        let widget = pdf.push(format!(
            "<< /Type /Annot /Subtype /Widget /Parent {choice} /Rect [72 {y} 86 {}] \
             /F 4 /P {page} /AS /{state} /AP << /N << /{name} {on} /Off {off} >> >> >>",
            y + 14
        ));
        radio_widgets.push(widget);
    }
    pdf.set(
        &choice,
        format!(
            "<< /FT /Btn /Ff {} /T (choice) {appearance} /V /one /Kids [{}] >>",
            1 << 15,
            radio_widgets.join(" ")
        ),
    );
    let mut options = String::new();
    for index in 0..101 {
        options.push_str(&format!("(option {index})"));
    }
    let colour = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff {} /T (colour) \
         /Rect [72 560 220 584] /F 4 /P {page} {appearance} \
         /Opt [{options}] /V (option 0) >>",
        1 << 17
    ));
    let list = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (plain list) \
         /Rect [72 520 220 544] /F 4 /P {page} {appearance} >>"
    ));
    let unnamed = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /Rect [72 480 220 504] \
         /F 4 /P {page} {appearance} >>"
    ));
    let pageless = pdf.push(format!("<< /FT /Tx /T (pageless) {appearance} >>"));
    let push = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff {} /T (button) \
         /Rect [72 440 120 464] /F 4 /P {page} {appearance} >>",
        1 << 16
    ));
    let mut fields = vec![
        text.clone(),
        agree.clone(),
        multi.clone(),
        pending.clone(),
        choice.clone(),
        colour.clone(),
        list.clone(),
        unnamed.clone(),
        pageless,
        push.clone(),
    ];
    for index in 0..1_000 {
        fields.push(pdf.push(format!(
            "<< /FT /Tx /T (field {index}) {appearance} /V (value {index}) >>"
        )));
    }
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {helvetica} >> >> /Contents {content} \
             /Annots [{text} {agree} {multi} {pending} {} {colour} {list} {unnamed} {push}] >>",
            radio_widgets.join(" ")
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(
        &acroform,
        format!(
            "<< /Fields [{}] {appearance} \
             /DR << /Font << /Helv {helvetica} >> >> >>",
            fields.join(" ")
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// The annotation subtypes a mark names, in the order the reading reports them.
const PDF_ANNOTATION_KINDS: &[(&str, &str)] = &[
    ("Text", "A note"),
    ("FreeText", "Free text"),
    ("Highlight", "A highlight"),
    ("Underline", "An underline"),
    ("Squiggly", "A squiggle"),
    ("StrikeOut", "A strikeout"),
    ("Ink", "Ink strokes"),
    ("Square", "A square"),
    ("Circle", "A circle"),
    ("Polygon", "A polygon"),
    ("PolyLine", "A polyline"),
    ("Line", "A line"),
    ("Caret", "A caret"),
    ("Stamp", "A stamp"),
];

/// A one-page PDF carrying an annotation of every kind the reading names, one with an author,
/// and enough further notes that the list is cut at the reading's bound.
#[must_use]
pub fn pdf_every_annotation() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (Page text beside every kind of mark) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let mut annots = Vec::new();
    for (subtype, contents) in PDF_ANNOTATION_KINDS {
        annots.push(pdf.push(format!(
            "<< /Type /Annot /Subtype /{subtype} /Rect [72 700 92 720] \
             /Contents ({contents}) /P {page} >>"
        )));
    }
    // An authored note, and a signature widget: the one kind of Widget the list names.
    annots.push(pdf.push(format!(
        "<< /Type /Annot /Subtype /Text /Rect [100 700 120 720] \
         /T (Ivan Petrov) /Contents (An authored note) /P {page} >>"
    )));
    annots.push(pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Sig /T (signature) \
         /Rect [130 700 150 720] /P {page} >>"
    )));
    // Past the reading's marks bound: more notes than it names, so the truncation is said.
    for index in 0..1_000 {
        annots.push(pdf.push(format!(
            "<< /Type /Annot /Subtype /Text /Rect [0 0 10 10] \
             /Contents (filler {index}) /P {page} >>"
        )));
    }
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{}] >>",
            annots.join(" ")
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A one-page PDF carrying a `/Sound` annotation: media the reading never shows.
#[must_use]
pub fn pdf_media_annotation() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (Page text beside a sound) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let sound = pdf.push(format!(
        "<< /Type /Annot /Subtype /Sound /Rect [72 700 92 720] \
         /Sound << /Type /Sound /R 44100 /C 1 >> /P {page} >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{sound}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A one-page PDF carrying a `/FileAttachment` annotation whose file spec names an embedded file.
#[must_use]
pub fn pdf_attached_file() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (Page text beside an attachment) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let embedded = pdf.stream("/Type /EmbeddedFile", b"the attached file's bytes");
    let filespec = pdf.push(format!(
        "<< /Type /Filespec /F (notes.txt) /EF << /F {embedded} >> >>"
    ));
    let attachment = pdf.push(format!(
        "<< /Type /Annot /Subtype /FileAttachment /Rect [72 700 92 720] \
         /Contents (An attached file) /FS {filespec} /P {page} >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{attachment}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A one-page PDF whose Info dictionary states every entry the description names.
#[must_use]
pub fn pdf_described() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (A page with a description) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let info = pdf.push(
        "<< /Title (Quarterly report) /Author (Anna Petrova) /Subject (Sales) \
         /Keywords (sales, quarterly) /Creator (Writer) /Producer (MahBot) \
         /CreationDate (D:20240115093000Z) /ModDate (D:20240216120000+03'00') >>",
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, &format!(" /Info {info}"))
}

/// A two-page PDF whose pages state no `/MediaBox`: the text of both is lost.
#[must_use]
pub fn pdf_without_media_box() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    for index in 0..2 {
        let content = pdf.stream(
            "",
            format!(
                "BT /F1 24 Tf 72 700 Td (Page {} text long enough to read) Tj ET",
                index + 1
            )
            .as_bytes(),
        );
        let page = pdf.reserve();
        kids.push(page.clone());
        pdf.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} \
                 /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
            ),
        );
    }
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A one-page PDF whose `/AcroForm` declares no `/Fields`: the form could not be read.
#[must_use]
pub fn pdf_form_no_fields() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (A form with no field list) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.push("<< /DA (/Helv 0 Tf 0 g) >>");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// A one-page PDF whose `/AcroForm` holds only a pushbutton: no field a fill can reach.
#[must_use]
pub fn pdf_pushbutton_form() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (A form with only a button) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let acroform = pdf.reserve();
    let appearance = "/DA (/Helv 0 Tf 0 g)";
    let button = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff {} /T (button) \
         /Rect [72 700 120 724] /F 4 /P {page} {appearance} >>",
        1 << 16
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{button}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(&acroform, format!("<< /Fields [{button}] {appearance} >>"));
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm {acroform} >>"
    ));
    pdf.finish(&catalog, "")
}

/// A two-page PDF whose eight image XObjects are all delivered, beside three the reading names as
/// skipped for each reason it has.
#[must_use]
pub fn pdf_many_images() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let samples = picture_samples();
    let mut images = Vec::new();
    for _ in 0..8 {
        images.push(pdf.stream(
            "/Type /XObject /Subtype /Image /Width 4 /Height 2 \
             /ColorSpace /DeviceRGB /BitsPerComponent 8",
            &samples,
        ));
    }
    let unsupported = pdf.stream("/Type /XObject /Subtype /Image", b"");
    let failed = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 4 /Height 2 \
         /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode",
        b"not a deflate stream",
    );
    let oversized = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 20000 /Height 20000 \
         /ColorSpace /DeviceRGB /BitsPerComponent 8",
        b"",
    );
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    for page_index in 0..2 {
        let first = page_index * 4;
        let xobjects = format!(
            "/Im1 {} /Im2 {} /Im3 {} /Im4 {} /Skip1 {unsupported} /Skip2 {failed} /Skip3 {oversized}",
            images[first],
            images[first + 1],
            images[first + 2],
            images[first + 3],
        );
        let content = pdf.stream(
            "",
            format!(
                "BT /F1 12 Tf 40 800 Td (Page {} with four pictures on it) Tj ET \
                 q 40 0 0 40 40 700 cm /Im1 Do Q q 40 0 0 40 100 700 cm /Im2 Do Q \
                 q 40 0 0 40 160 700 cm /Im3 Do Q q 40 0 0 40 220 700 cm /Im4 Do Q",
                page_index + 1
            )
            .as_bytes(),
        );
        let page = pdf.reserve();
        kids.push(page.clone());
        pdf.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /Font << /F1 {font} >> /XObject << {xobjects} >> >> \
                 /Contents {content} >>"
            ),
        );
    }
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

// ── pdf: the edit corpus ────────────────────────────────────────────────────────────────────

/// One A4 page whose `/Rotate 90` sits on the `/Pages` node: the rotation is inherited, so a writer
/// has to resolve it before it can place anything.
#[must_use]
pub fn pdf_rotated_page() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 18 Tf 72 760 Td (Rotated page text) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 /Rotate 90 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// Two A4 pages carrying every document-level structure a merge must drop and an in-place action
/// must keep: a picture, a filled form field, an attachment, an outline, page labels, a structure
/// tree, marked content and a description.
#[must_use]
pub fn pdf_rich() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let image = pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Image /Width {PICTURE_WIDTH} /Height {PICTURE_HEIGHT} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8"
        ),
        &picture_samples(),
    );
    let pages = pdf.reserve();
    let page_one = pdf.reserve();
    let page_two = pdf.reserve();
    let embedded = pdf.stream("/Type /EmbeddedFile", b"the attached file's bytes");
    let filespec = pdf.push(format!(
        "<< /Type /Filespec /F (notes.txt) /EF << /F {embedded} >> >>"
    ));
    let widget = pdf.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (field) /V (Ada) /Rect [72 620 272 644] \
         /P {page_one} /F 4 >>"
    ));
    let attachment = pdf.push(format!(
        "<< /Type /Annot /Subtype /FileAttachment /Rect [300 620 320 640] \
         /Contents (An attached file) /FS {filespec} /P {page_one} >>"
    ));
    let note = pdf.push(format!(
        "<< /Type /Annot /Subtype /Text /Rect [72 700 92 720] /Contents (A note) /P {page_two} >>"
    ));
    let outlines = pdf.reserve();
    let item = pdf.push(format!(
        "<< /Title (Chapter) /Parent {outlines} /Dest [{page_one} /Fit] >>"
    ));
    pdf.set(
        &outlines,
        format!("<< /Type /Outlines /First {item} /Last {item} /Count 1 >>"),
    );
    let structure = pdf.push("<< /Type /StructTreeRoot /K [] >>");
    let content_one = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 780 Td (Rich page one) Tj ET q 80 0 0 40 72 700 cm /Im1 Do Q",
    );
    let content_two = pdf.stream("", b"BT /F1 18 Tf 72 760 Td (Rich page two) Tj ET");
    pdf.set(
        &page_one,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> /XObject << /Im1 {image} >> >> \
             /Contents {content_one} /Annots [{widget} {attachment}] >>"
        ),
    );
    pdf.set(
        &page_two,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content_two} \
             /Annots [{note}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page_one} {page_two}] /Count 2 >>"),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} /AcroForm << /Fields [{widget}] >> \
         /Outlines {outlines} /PageLabels << /Nums [0 << /S /D >>] >> \
         /StructTreeRoot {structure} /MarkInfo << /Marked true >> \
         /Names << /EmbeddedFiles << /Names [(notes.txt) {filespec}] >> >> >>"
    ));
    let info = pdf.push(
        "<< /Title (Rich document) /Author (Ada) /Subject (Everything it holds) \
         /Keywords (one, two) /Producer (reference) \
         /CreationDate (D:20200101000000Z) /ModDate (D:20200101000000Z) >>",
    );
    pdf.finish(&catalog, &format!(" /Info {info}"))
}

/// One PDF carrying the shapes a page report names and leaves alone: an unusable font, an
/// undecodable picture, an annotation without an appearance or without a rectangle, form groups the
/// engine does not composite as stated, and a plain group with an unused graphics state and a drawn
/// annotation.
#[must_use]
pub fn pdf_render_limits() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let unusable = pdf.push("<< /Type /Font /Subtype /Bogus /BaseFont /Unusable >>");
    let bad_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 4 /Height 2 \
         /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode",
        b"not a jpeg image",
    );
    let appearance = pdf.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 1 1]",
        b"1 0 0 rg 0 0 1 1 re f",
    );
    let form = pdf_group_form;
    let non_isolated = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let knockout = form(
        &mut pdf,
        "/I true /K true",
        "",
        b"0 0 1 rg 0 0 100 100 re f",
    );
    let blended = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /BM /Multiply /ca 0.5 >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let plain = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /Unused << /BM /Multiply /ca 0.5 >> >>",
        b"0 0 1 rg 0 0 100 100 re f",
    );
    let pages = pdf.reserve();
    let note = pdf.push(format!(
        "<< /Type /Annot /Subtype /Text /Rect [72 700 92 720] /Contents (A note) /P {pages} >>"
    ));
    let no_rect = pdf.push(format!(
        "<< /Type /Annot /Subtype /Stamp /AP << /N {appearance} >> /P {pages} >>"
    ));
    let drawn = pdf.push(format!(
        "<< /Type /Annot /Subtype /Square /Rect [72 600 120 640] /AP << /N {appearance} >> /P {pages} >>"
    ));
    let mut kids = Vec::new();
    let mut add = |content: &str, resources: &str, annots: &str, group: &str| {
        pdf_page(
            &mut pdf,
            &pages,
            &mut kids,
            content,
            resources,
            &format!("{annots}{group}"),
        );
    };
    add(
        "BT /Bad 24 Tf 72 760 Td (Unusable font) Tj ET",
        &format!("/Font << /Bad {unusable} >>"),
        "",
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Undecodable image) Tj ET q 80 0 0 40 72 700 cm /Im1 Do Q",
        &format!("/Font << /F1 {font} >> /XObject << /Im1 {bad_image} >>"),
        "",
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Annotation without appearance) Tj ET",
        &format!("/Font << /F1 {font} >>"),
        &format!(" /Annots [{note}]"),
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Annotation without rectangle) Tj ET",
        &format!("/Font << /F1 {font} >>"),
        &format!(" /Annots [{no_rect}]"),
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Non-isolated group) Tj ET q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/Font << /F1 {font} >> /XObject << /Fm1 {non_isolated} >>"),
        "",
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Knockout group) Tj ET q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/Font << /F1 {font} >> /XObject << /Fm1 {knockout} >>"),
        "",
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Blended group) Tj ET q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/Font << /F1 {font} >> /XObject << /Fm1 {blended} >>"),
        "",
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Plain group) Tj ET q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/Font << /F1 {font} >> /XObject << /Fm1 {plain} >>"),
        &format!(" /Annots [{drawn}]"),
        "",
    );
    add(
        "BT /F1 18 Tf 72 760 Td (Page group isolated) Tj ET",
        &format!("/Font << /F1 {font} >>"),
        "",
        " /Group << /S /Transparency /I false >>",
    );
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One PDF whose page carries content annotations the page cannot draw, non-content annotations,
/// hidden annotations and a content annotation whose appearance resolves.
#[must_use]
pub fn pdf_render_annotations() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 18 Tf 72 760 Td (Annotations) Tj ET");
    let appearance = pdf.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 1 1]",
        b"1 0 0 rg 0 0 1 1 re f",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let annot =
        |pdf: &mut PdfObjects, body: &str| pdf.push(format!("<< /Type /Annot {body} /P {page} >>"));
    let note = annot(
        &mut pdf,
        "/Subtype /Text /Rect [72 700 92 720] /Contents (A note)",
    );
    let square = annot(
        &mut pdf,
        &format!("/Subtype /Square /Rect [72 660 120 700] /AP << /N {appearance} >>"),
    );
    let no_rect = annot(
        &mut pdf,
        &format!("/Subtype /FreeText /AP << /N {appearance} >>"),
    );
    let widget = annot(
        &mut pdf,
        "/Subtype /Widget /FT /Tx /T (field) /Rect [72 620 272 644]",
    );
    let attachment = annot(
        &mut pdf,
        "/Subtype /FileAttachment /Rect [300 620 320 640] \
         /FS << /Type /Filespec /F (notes.txt) >>",
    );
    let link = annot(&mut pdf, "/Subtype /Link /Rect [72 580 120 600]");
    let popup = annot(&mut pdf, "/Subtype /Popup /Rect [72 560 120 580]");
    let redact = annot(&mut pdf, "/Subtype /Redact /Rect [72 540 120 560]");
    let printer = annot(&mut pdf, "/Subtype /PrinterMark /Rect [72 520 120 540]");
    let hidden = annot(
        &mut pdf,
        "/Subtype /Text /F 2 /Rect [72 500 92 520] /Contents (hidden)",
    );
    let no_view = annot(&mut pdf, "/Subtype /Highlight /F 32 /Rect [72 480 120 500]");
    let signature = annot(
        &mut pdf,
        "/Subtype /Widget /FT /Sig /T (signature) /Rect [130 700 150 720]",
    );
    let unresolved = annot(
        &mut pdf,
        "/Subtype /FreeText /Rect [72 460 120 480] /AP << /N << >> >>",
    );
    let unresolved_link = annot(
        &mut pdf,
        "/Subtype /Link /Rect [72 440 120 460] /AP << /N << >> >>",
    );
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{note} {square} {no_rect} {widget} {attachment} {link} {popup} \
             {redact} {printer} {hidden} {no_view} {signature} {unresolved} \
             {unresolved_link}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One PDF whose pages carry each transparency-group shape: form groups that are not isolated,
/// knockout, blended or translucent, text inside a composited group, an empty group invoked under
/// one, a plain group with an unused graphics state, a page's own group, a nested group, and a
/// pattern that resolves its own resources.
#[must_use]
pub fn pdf_render_groups() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let form = pdf_group_form;
    let non_isolated = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let knockout = form(
        &mut pdf,
        "/I true /K true",
        "",
        b"0 0 1 rg 0 0 100 100 re f",
    );
    let blended = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /BM /Multiply >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let translucent = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let plain = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /Unused << /BM /Multiply /ca 0.5 >> >>",
        b"0 0 1 rg 0 0 100 100 re f",
    );
    let applied_unused = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs Q 0 0 1 rg 0 0 100 100 re f",
    );
    let inner = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let outer = pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
             /Group << /S /Transparency /I true >> \
             /Resources << /XObject << /Inner {inner} >> >>"
        ),
        b"q 1 0 0 1 0 0 cm /Inner Do Q",
    );
    let omitted_isolation = form(&mut pdf, "", "", b"0 0 1 rg 0 0 100 100 re f");
    let array_blend = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /BM [/Normal /Multiply] >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let reset_inner = pdf.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
         /Resources << /ExtGState << /GS2 << /ca 1 >> >> >>",
        b"q /GS2 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let reset_outer = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Inner {reset_inner} >>"),
        b"q /GS1 gs /Inner Do Q",
    );
    let malformed = pdf.stream(
        "/Type /XObject /Subtype /Form /Resources << >>",
        b"0 0 1 rg 0 0 100 100 re f",
    );
    let malformed_outer = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Bad {malformed} >>"),
        b"q /GS1 gs /Bad Do Q",
    );
    let pattern_group = form(&mut pdf, "", "", b"0 0 1 rg 0 0 10 10 re f");
    let pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /XObject << /Fm1 {pattern_group} >> >>"
        ),
        b"/Fm1 Do",
    );
    let glyph_group = form(&mut pdf, "", "", b"0 0 1 rg 0 0 100 100 re f");
    let glyph = pdf.stream("", b"600 0 d0 0 0 1 rg 0 0 100 100 re f /Fm1 Do");
    let type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /G1 {glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /G1] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /XObject << /Fm1 {glyph_group} >> >> >>"
    ));
    let text_blended = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /BM /Multiply >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_translucent = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_plain = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {font} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let empty = form(&mut pdf, "/I true", "", b"");
    let empty_under_opacity = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Inner {empty} >>"),
        b"q /GS1 gs /Inner Do Q",
    );
    let empty_under_blend = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /BM /Multiply >> >> /XObject << /Inner {empty} >>"),
        b"q /GS1 gs /Inner Do Q",
    );
    let pattern_without_resources = pdf.stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
         /BBox [0 0 10 10] /XStep 10 /YStep 10",
        b"/Fm1 Do",
    );
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    let mut add = |content: &str, resources: &str, group: &str| {
        pdf_page(&mut pdf, &pages, &mut kids, content, resources, group);
    };
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {non_isolated} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {knockout} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {blended} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {translucent} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {plain} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {applied_unused} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {outer} >>"),
        "",
    );
    add(
        "0 0 1 rg 0 0 100 100 re f",
        "",
        " /Group << /S /Transparency /I false >>",
    );
    add(
        "0 0 1 rg 0 0 100 100 re f",
        "",
        " /Group << /S /Transparency /I true /K true >>",
    );
    add(
        "q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        " /Group << /S /Transparency /I true >>",
    );
    add(
        "q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {omitted_isolation} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {array_blend} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {reset_outer} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {malformed_outer} >>"),
        "",
    );
    add(
        "q /Pattern cs /P1 scn 0 0 100 100 re f Q",
        &format!("/Pattern << /P1 {pattern} >>"),
        "",
    );
    add(
        "BT /F1 24 Tf 72 700 Td (A) Tj ET",
        &format!("/Font << /F1 {type3} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {text_blended} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {text_translucent} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {text_plain} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {empty_under_opacity} >>"),
        "",
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {empty_under_blend} >>"),
        "",
    );
    add(
        "q /Pattern cs /P1 scn 0 0 100 100 re f Q",
        &format!(
            "/Pattern << /P1 {pattern_without_resources} >> \
             /XObject << /Fm1 {pattern_group} >>"
        ),
        "",
    );
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One PDF carrying the scan's edge cases: fill and stroke alpha, invisible text, inherited text
/// and fill pattern, hidden optional content, malformed images, patterns, shadings, blend arrays
/// and Type 3 fonts, fallback fonts, pattern-filled text, ExtGState fonts and group invocation
/// alpha.
#[must_use]
pub fn pdf_render_group_edges() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let form = pdf_group_form;
    let image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 \
         /ColorSpace /DeviceGray /BitsPerComponent 8",
        &[0],
    );
    let malformed_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Height 1 \
         /ColorSpace /DeviceGray /BitsPerComponent 8",
        &[0],
    );
    let shading = "<< /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 100 0] \
                    /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >>";
    let fill_stroke_alpha = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /CA 0.5 >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let stroke_fill_alpha = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs 0 0 1 RG 10 w 0 0 100 100 re S Q",
    );
    let fill_fill_alpha = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let stroke_stroke_alpha = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /CA 0.5 >> >>",
        b"q /GS1 gs 0 0 1 RG 10 w 0 0 100 100 re S Q",
    );
    let text_stroke_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /CA 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_fill_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_invisible = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT 3 Tr /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_clip = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT 7 Tr /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_fill_clip = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT 4 Tr /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_stroke = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /CA 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT 1 Tr /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let text_stroke_fill_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {font} >>"),
        b"q /GS1 gs BT 1 Tr /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let image_fill_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Im1 {image} >>"),
        b"q /GS1 gs 40 0 0 40 40 40 cm /Im1 Do Q",
    );
    let image_stroke_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /CA 0.5 >> >> /XObject << /Im1 {image} >>"),
        b"q /GS1 gs 40 0 0 40 40 40 cm /Im1 Do Q",
    );
    let shading_fill_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 {shading} >>"),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let shading_stroke_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /CA 0.5 >> >> /Shading << /Sh1 {shading} >>"),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let malformed_image_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Bad {malformed_image} >>"),
        b"q /GS1 gs /Bad Do Q",
    );
    let glyph_group = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let glyph = pdf.stream("", b"600 0 d0 /GlyphGroup Do");
    let plain_glyph = pdf.stream("", b"600 0 d0 0 0 1 rg 0 0 100 100 re f");
    let type3 = |pdf: &mut PdfObjects, encoding: &str, procs: &str, first: u8, widths: &str| {
        pdf.push(format!(
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
             /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << {procs} >> {encoding} \
             /FirstChar {first} /LastChar {first} /Widths [{widths}] \
             /Resources << /XObject << /GlyphGroup {glyph_group} >> >> >>"
        ))
    };
    let win_ansi_type3 = type3(
        &mut pdf,
        "/Encoding /WinAnsiEncoding",
        &format!("/Euro {glyph}"),
        128,
        "600",
    );
    let base_less_type3 = type3(
        &mut pdf,
        "/Encoding << /Type /Encoding /Differences [65 /G1] >>",
        &format!("/G1 {plain_glyph} /B {glyph}"),
        66,
        "600",
    );
    let standard_type3 = type3(
        &mut pdf,
        "/Encoding /StandardEncoding",
        &format!("/B {glyph}"),
        66,
        "600",
    );
    let no_encoding_type3 = type3(&mut pdf, "", &format!("/A {glyph}"), 65, "600");
    let inherited_font_group = form(&mut pdf, "/I true", "", b"BT 72 700 Td (A) Tj ET");
    let pattern_group = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 10 10 re f");
    let pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /XObject << /PatGroup {pattern_group} >> >>"
        ),
        b"/PatGroup Do",
    );
    let pattern_no_paint_type = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /XObject << /PatGroup {pattern_group} >> >>"
        ),
        b"/PatGroup Do",
    );
    let inherited_pattern_group = form(&mut pdf, "/I true", "", b"0 0 100 100 re f");
    let ocg = pdf.push("<< /Type /OCG /Name (hidden) >>");
    let hidden_form = pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /OC {ocg} \
             /Group << /S /Transparency /I false >>"
        ),
        b"0 0 1 rg 0 0 100 100 re f",
    );
    let hidden_bdc_form = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let inherited_type3 = type3(
        &mut pdf,
        "/Encoding << /Type /Encoding /Differences [65 /G1] >>",
        &format!("/G1 {glyph}"),
        65,
        "600",
    );
    let no_font_ascii = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs BT 72 700 Td (A) Tj ET Q",
    );
    let no_font_non_ascii = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs BT 72 700 Td (\\200) Tj ET Q",
    );
    let no_font_next_line = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs BT 72 700 Td (A) ' ET Q",
    );
    let no_font_parameters = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs BT 72 700 Td 0 0 (A) \" ET Q",
    );
    let malformed_shading = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >> \
         /Shading << /Sh1 << /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 100 0] >> >>",
        b"q /GS1 gs /Sh1 sh Q",
    );
    let blend_array_non_name = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /BM [5 /Multiply] >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
    );
    let malformed_width_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /G1 {glyph} >> \
         /Encoding << /Type /Encoding /Differences [128 /G1] >> \
         /FirstChar 66 /LastChar 65 /Widths [] \
         /Resources << /XObject << /GlyphGroup {glyph_group} >> >> >>"
    ));
    let malformed_width_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {malformed_width_type3} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (\\200) Tj ET Q",
    );
    let text_pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /XObject << /PatGroup {pattern_group} >> >>"
        ),
        b"/PatGroup Do",
    );
    let text_pattern_opacity = pdf.stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
         /BBox [0 0 10 10] /XStep 10 /YStep 10 \
         /Resources << /ExtGState << /GS1 << /ca 0.5 >> >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 10 10 re f Q",
    );
    let text_pattern_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {font} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let ext_font_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /G1 {glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /G1] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /XObject << /GlyphGroup {glyph_group} >> >> >>"
    ));
    let ext_font_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /Font [{ext_font_type3} 24] >> >>"),
        b"q /GS1 gs BT 72 700 Td (A) Tj ET Q",
    );
    let invalid_pattern_alpha = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Pattern << /P1 {pattern_no_paint_type} >>"),
        b"q /GS1 gs /Pattern cs /P1 scn 0 0 100 100 re f Q",
    );
    let stroke_inner_group = form(&mut pdf, "/I true", "", b"0 0 1 RG 10 w 0 0 100 100 re S");
    let stroke_alpha_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /CA 0.5 >> >> /XObject << /Inner {stroke_inner_group} >>"),
        b"q /GS1 gs /Inner Do Q",
    );
    let fill_inner_group = form(&mut pdf, "/I true", "", b"0 0 1 rg 0 0 100 100 re f");
    let fill_alpha_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Inner {fill_inner_group} >>"),
        b"q /GS1 gs /Inner Do Q",
    );
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    let mut add = |content: &str, resources: &str| {
        pdf_page(&mut pdf, &pages, &mut kids, content, resources, "");
    };
    for form in [
        &fill_stroke_alpha,
        &stroke_fill_alpha,
        &fill_fill_alpha,
        &stroke_stroke_alpha,
        &text_stroke_alpha,
        &text_fill_alpha,
        &image_fill_alpha,
        &image_stroke_alpha,
        &shading_fill_alpha,
        &shading_stroke_alpha,
        &text_invisible,
        &text_clip,
        &text_fill_clip,
        &text_stroke,
        &text_stroke_fill_alpha,
        &malformed_image_group,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {form} >>"),
        );
    }
    add(
        "BT /F1 24 Tf ET q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/Font << /F1 {inherited_type3} >> /XObject << /Fm1 {inherited_font_group} >>"),
    );
    add(
        "q /Pattern cs /P1 scn /Fm1 Do Q",
        &format!("/Pattern << /P1 {pattern} >> /XObject << /Fm1 {inherited_pattern_group} >>"),
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {hidden_form} >>"),
    );
    add(
        "/Tag /OC1 BDC q 1 0 0 1 72 700 cm /Fm1 Do Q EMC",
        &format!("/Properties << /OC1 {ocg} >> /XObject << /Fm1 {hidden_bdc_form} >>"),
    );
    add(
        "q /Pattern cs /P1 scn 0 0 100 100 re f Q",
        &format!("/Pattern << /P1 {pattern_no_paint_type} >>"),
    );
    add(
        "BT /F1 24 Tf 72 700 Td (\\200) Tj ET",
        &format!("/Font << /F1 {win_ansi_type3} >>"),
    );
    add(
        "BT /F1 24 Tf 72 700 Td (B) Tj ET",
        &format!("/Font << /F1 {base_less_type3} >>"),
    );
    add(
        "BT /F1 24 Tf 72 700 Td (B) Tj ET",
        &format!("/Font << /F1 {standard_type3} >>"),
    );
    add(
        "BT /F1 24 Tf 72 700 Td (A) Tj ET",
        &format!("/Font << /F1 {no_encoding_type3} >>"),
    );
    for form in [
        &no_font_ascii,
        &no_font_non_ascii,
        &malformed_shading,
        &blend_array_non_name,
        &malformed_width_group,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {form} >>"),
        );
    }
    for pattern in [&text_pattern, &text_pattern_opacity] {
        add(
            "q /Pattern cs /P1 scn /Fm1 Do Q",
            &format!("/Pattern << /P1 {pattern} >> /XObject << /Fm1 {text_pattern_group} >>"),
        );
    }
    for form in [
        &ext_font_group,
        &invalid_pattern_alpha,
        &stroke_alpha_group,
        &fill_alpha_group,
        &no_font_next_line,
        &no_font_parameters,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {form} >>"),
        );
    }
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} \
         /OCProperties << /OCGs [{ocg}] /D << /OFF [{ocg}] >> >> >>"
    ));
    pdf.finish(&catalog, "")
}

/// One PDF carrying the group scan's invocation, route and undrawn-content edge cases.
#[must_use]
pub fn pdf_render_group_more() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let form = pdf_group_form;
    let pattern_group = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 10 10 re f");
    let pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /XObject << /PatGroup {pattern_group} >> >>"
        ),
        b"/PatGroup Do",
    );
    let glyph_group = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let glyph = pdf.stream("", b"600 0 d0 /GlyphGroup Do");
    let type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /G1 {glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /G1] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /XObject << /GlyphGroup {glyph_group} >> >> >>"
    ));
    let shape_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 0 0 1 rg 0 0 100 100 re f");
    let shape_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] >>"
    ));
    let mask_group = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let no_font_mapped = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs BT 72 700 Td (\\241) Tj ET Q",
    );
    let plain_group = form(&mut pdf, "/I true", "", b"0 0 1 rg 0 0 100 100 re f");
    let stroke_only = form(&mut pdf, "/I true", "", b"0 0 1 RG 10 w 0 0 100 100 re S");
    let ca_stroke_outer = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Inner {stroke_only} >>"),
        b"q /GS1 gs /Inner Do Q",
    );
    let dummy_shading = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >> \
         /Shading << /Sh1 << /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 0 0] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >> >>",
        b"q /GS1 gs /Sh1 sh Q",
    );
    let mesh_shading = pdf.stream(
        "/ShadingType 4 /ColorSpace /DeviceGray \
         /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 \
         /Decode [0 1 0 1] /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >>",
        &[0; 32],
    );
    let mesh_bad_decode = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 {mesh_shading} >>"),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let undecodable_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 \
         /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode",
        b"not a jpeg",
    );
    let undecodable_image_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Bad {undecodable_image} >>"),
        b"q /GS1 gs /Bad Do Q",
    );
    let rejected_type0 = pdf.push(
        "<< /Type /Font /Subtype /Type0 /BaseFont /Foo \
         /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 >>] >>",
    );
    let rejected_type0_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {rejected_type0} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (\\200) Tj ET Q",
    );
    let shape_fill_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 0 0 1 rg 0 0 100 100 re f");
    let shape_stroke_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 0 0 1 RG 0 0 100 100 re S");
    let shape_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 \
         /ColorSpace /DeviceGray /BitsPerComponent 8",
        &[0],
    );
    let shape_image_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 /Img Do");
    let shape_group_inner = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let shape_group_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 /GlyphGroup Do");
    let shape_pattern_inner = form(&mut pdf, "/I false", "", b"0 0 1 rg 0 0 100 100 re f");
    let shape_pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /XObject << /G {shape_pattern_inner} >> >>"
        ),
        b"/G Do",
    );
    let shape_pattern_glyph = pdf.stream(
        "",
        b"600 0 0 0 100 100 d1 /Pattern cs /P1 scn 0 0 100 100 re S",
    );
    let shape_fill_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_fill_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] >>"
    ));
    let shape_stroke_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_stroke_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] >>"
    ));
    let shape_image_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_image_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /XObject << /Img {shape_image} >> >> >>"
    ));
    let shape_group_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_group_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /XObject << /GlyphGroup {shape_group_inner} >> >> >>"
    ));
    let shape_pattern_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_pattern_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /Pattern << /P1 {shape_pattern} >> >> >>"
    ));
    let rejected_type1 = pdf.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Foo \
         /FirstChar 65 /LastChar 64 /Widths [500] >>",
    );
    let empty_group = form(&mut pdf, "/I true", "", b"");
    let shape_stroke_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /CA 0.5 >> >> /Font << /F1 {shape_fill_type3} >>"),
        b"q /GS1 gs BT /F1 24 Tf 1 Tr 72 700 Td (A) Tj ET Q",
    );
    let shape_fill_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {shape_stroke_type3} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let shape_image_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {shape_image_type3} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
    );
    let shape_form_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {shape_group_type3} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let shape_pattern_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {shape_pattern_type3} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let rejected_type1_tj_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {rejected_type1} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (\\241) Tj ET Q",
    );
    let rejected_type1_next_line_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F1 {rejected_type1} >>"),
        b"q /GS1 gs BT /F1 24 Tf 72 700 Td (\\241) ' ET Q",
    );
    let stencil_pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 2 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /ExtGState << /GS1 << /ca 0.5 >> >> \
             /XObject << /PatGroup {mask_group} >> >>"
        ),
        b"q /GS1 gs /PatGroup Do Q",
    );
    let control_byte_group = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs BT 72 700 Td (\\000) Tj ET Q",
    );
    let shape_mask_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 q /GS1 gs 0 0 100 100 re f Q");
    let shape_mask_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_mask_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /ExtGState << /GS1 << /SMask << /S /Alpha /G {mask_group} >> >> >> >> >>"
    ));
    let no_color_space_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8",
        &[0],
    );
    let bad_smask = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Filter /DCTDecode",
        b"not a jpeg",
    );
    let bad_smask_image = pdf.stream(
        &format!(
            "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray \
             /BitsPerComponent 8 /SMask {bad_smask}"
        ),
        &[0],
    );
    let bad_flag_mesh = pdf.stream(
        "/ShadingType 4 /ColorSpace /DeviceGray \
         /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 1 0 1]",
        &[1; 32],
    );
    let empty_patch_mesh = pdf.stream(
        "/ShadingType 6 /ColorSpace /DeviceGray \
         /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 1 0 1]",
        &[3; 256],
    );
    let no_color_space_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Bad {no_color_space_image} >>"),
        b"q /GS1 gs /Bad Do Q",
    );
    let bad_smask_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Bad {bad_smask_image} >>"),
        b"q /GS1 gs /Bad Do Q",
    );
    let bad_flag_mesh_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 {bad_flag_mesh} >>"),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let empty_patch_mesh_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 {empty_patch_mesh} >>"),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let indexed_group = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 << /ShadingType 2 \
         /ColorSpace [/Indexed /DeviceRGB 1 <00>] /Coords [0 0 10 10] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >> >>",
        b"q /GS1 gs /Sh1 sh Q",
    );
    let bad_icc = pdf.stream("/N 3 /Alternate /DeviceGray", b"not an icc profile");
    let icc_group = form(
        &mut pdf,
        "/I true",
        &format!(
            "/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 << /ShadingType 2 \
             /ColorSpace [/ICCBased {bad_icc}] /Coords [0 0 10 10] \
             /Function [<< /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >>] >> >>"
        ),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let shape_blend_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 /GS1 gs 0 0 100 100 re f");
    let shape_blend_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_blend_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /ExtGState << /GS1 << /BM /Multiply >> >> >> >>"
    ));
    let shape_blend_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {shape_blend_type3} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let stencil_blend_pattern = pdf.stream(
        "/Type /Pattern /PatternType 1 /PaintType 2 /TilingType 1 \
         /BBox [0 0 10 10] /XStep 10 /YStep 10 \
         /Resources << /ExtGState << /GS1 << /BM /Multiply >> >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 10 10 re f Q",
    );
    let stencil_blend_group = form(
        &mut pdf,
        "/I true",
        &format!("/Pattern << /P1 {stencil_blend_pattern} >>"),
        b"q /Pattern cs /P1 scn 0 0 100 100 re f Q",
    );
    let nested_font = pdf.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    let shape_text_glyph = pdf.stream(
        "",
        b"600 0 0 0 100 100 d1 q /GS1 gs BT /F2 12 Tf 0 0 Td (A) Tj ET Q",
    );
    let shape_text_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_text_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /ExtGState << /GS1 << /ca 0.5 >> >> /Font << /F2 {nested_font} >> >> >>"
    ));
    let shape_text_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {shape_text_type3} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let stencil_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ImageMask true /BitsPerComponent 1",
        &[0x80],
    );
    let shape_mask_image_glyph = pdf.stream("", b"600 0 0 0 100 100 d1 q /GS1 gs /Img Do Q");
    let shape_mask_image_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_mask_image_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /ExtGState << /GS1 << /SMask << /S /Alpha /G {mask_group} >> >> >> \
         /XObject << /Img {stencil_image} >> >> >>"
    ));
    let shape_mask_image_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {shape_mask_image_type3} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let stencil_mask_pattern = pdf.stream(
        &format!(
            "/Type /Pattern /PatternType 1 /PaintType 2 /TilingType 1 \
             /BBox [0 0 10 10] /XStep 10 /YStep 10 \
             /Resources << /ExtGState << /GS1 << /SMask << /S /Alpha /G {mask_group} >> >> >> \
             /XObject << /Img {stencil_image} >> >>"
        ),
        b"q /GS1 gs /Img Do Q",
    );
    let stencil_mask_group = form(
        &mut pdf,
        "/I true",
        &format!("/Pattern << /P1 {stencil_mask_pattern} >>"),
        b"q /Pattern cs /P1 scn 0 0 100 100 re f Q",
    );
    let degenerate_mesh = pdf.stream(
        "/ShadingType 4 /ColorSpace /DeviceGray \
         /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 1 0 1] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >>",
        &[0; 256],
    );
    let degenerate_mesh_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /Shading << /Sh1 {degenerate_mesh} >>"),
        b"q /GS1 gs /Sh1 sh Q",
    );
    let shape_inner_alpha_glyph =
        pdf.stream("", b"600 0 0 0 100 100 d1 q /GS1 gs 0 0 100 100 re f Q");
    let shape_inner_alpha_type3 = pdf.push(format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A {shape_inner_alpha_glyph} >> \
         /Encoding << /Type /Encoding /Differences [65 /A] >> \
         /FirstChar 65 /LastChar 65 /Widths [600] \
         /Resources << /ExtGState << /GS1 << /ca 0.5 >> >> >> >>"
    ));
    let shape_inner_alpha_group = form(
        &mut pdf,
        "/I true",
        &format!("/Font << /F1 {shape_inner_alpha_type3} >>"),
        b"BT /F1 24 Tf 72 700 Td (A) Tj ET",
    );
    let bad_stencil_image = pdf.stream(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ImageMask true /BitsPerComponent 16",
        &[0],
    );
    let bad_stencil_image_group = form(
        &mut pdf,
        "/I true",
        &format!("/ExtGState << /GS1 << /ca 0.5 >> >> /XObject << /Img {bad_stencil_image} >>"),
        b"q /GS1 gs /Img Do Q",
    );
    let hidden_ocg = pdf.push("<< /Type /OCG /Name (hidden) >>");
    let hidden_annotation_appearance = form(
        &mut pdf,
        "/I true",
        "/ExtGState << /GS1 << /ca 0.5 >> >>",
        b"q /GS1 gs 0 0 1 rg 0 0 10 10 re f Q",
    );
    let hidden_annotation = pdf.push(format!(
        "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] \
         /AP << /N {hidden_annotation_appearance} >> >>"
    ));
    let pages = pdf.reserve();
    let mut kids = Vec::new();
    let mut add = |content: &str, resources: &str| {
        pdf_page(&mut pdf, &pages, &mut kids, content, resources, "");
    };
    for form in [&no_font_mapped, &ca_stroke_outer] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {form} >>"),
        );
    }
    for state in ["/ca 0.5", "/BM /Multiply"] {
        add(
            "q /GS1 gs /Fm1 Do Q",
            &format!("/ExtGState << /GS1 << {state} >> >> /XObject << /Fm1 {plain_group} >>"),
        );
    }
    add(
        "q /GS1 gs BT 72 700 Td (A) Tj ET Q",
        &format!("/ExtGState << /GS1 << /Font [{type3} 24] >> >>"),
    );
    add(
        "q /GS1 gs 0 0 1 rg 0 0 100 100 re f Q",
        &format!("/ExtGState << /GS1 << /SMask << /S /Alpha /G {mask_group} >> >> >>"),
    );
    add(
        "q /Pattern cs /P1 scn BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
        &format!("/Pattern << /P1 {pattern} >> /Font << /F1 {shape_type3} >>"),
    );
    for form in [
        &dummy_shading,
        &mesh_bad_decode,
        &undecodable_image_group,
        &rejected_type0_group,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {form} >>"),
        );
    }
    add(
        "q /GS1 gs /Pattern cs /P1 scn 0 0 100 100 re f Q",
        "/ExtGState << /GS1 << /ca 0.5 >> >> \
         /Pattern << /P1 << /Shading << /ShadingType 2 /ColorSpace /DeviceGray \
         /Coords [0 0 0 0] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >> >> >> >>",
    );
    for group in [
        &shape_stroke_group,
        &shape_fill_group,
        &shape_image_group,
        &shape_form_group,
        &shape_pattern_group,
        &rejected_type1_tj_group,
        &rejected_type1_next_line_group,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {group} >>"),
        );
    }
    add(
        "q /GS1 gs /Fm1 Do Q",
        &format!(
            "/ExtGState << /GS1 << /SMask << /S /Alpha /G {mask_group} >> >> >> \
             /XObject << /Fm1 {empty_group} >>"
        ),
    );
    add(
        "q /Pattern cs /P1 scn 0 0 100 100 re f Q",
        &format!("/Pattern << /P1 {stencil_pattern} >>"),
    );
    add(
        "q 1 0 0 1 72 700 cm /Fm1 Do Q",
        &format!("/XObject << /Fm1 {control_byte_group} >>"),
    );
    add(
        "q BT /F1 24 Tf 72 700 Td (A) Tj ET Q",
        &format!("/Font << /F1 {shape_mask_type3} >>"),
    );
    for group in [
        &no_color_space_group,
        &bad_smask_group,
        &bad_flag_mesh_group,
        &empty_patch_mesh_group,
        &indexed_group,
        &icc_group,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {group} >>"),
        );
    }
    for group in [
        &shape_blend_group,
        &stencil_blend_group,
        &shape_text_group,
        &shape_mask_image_group,
        &stencil_mask_group,
        &degenerate_mesh_group,
        &shape_inner_alpha_group,
        &bad_stencil_image_group,
    ] {
        add(
            "q 1 0 0 1 72 700 cm /Fm1 Do Q",
            &format!("/XObject << /Fm1 {group} >>"),
        );
    }
    pdf_page(
        &mut pdf,
        &pages,
        &mut kids,
        "/Tag /OC1 BDC",
        &format!("/Properties << /OC1 {hidden_ocg} >>"),
        &format!(" /Annots [{hidden_annotation}]"),
    );
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!(
        "<< /Type /Catalog /Pages {pages} \
         /OCProperties << /OCGs [{hidden_ocg}] /D << /OFF [{hidden_ocg}] >> >> >>"
    ));
    pdf.finish(&catalog, "")
}

/// One PDF whose forms nest past the report scan's depth bound: the scan stops and names its bound.
#[must_use]
pub fn pdf_deep_forms() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let depth = crate::vocabulary::vocabulary().render.pdf_scan_depth_max + 2;
    let mut next = pdf.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 10 10]",
        b"0 0 1 rg 0 0 10 10 re f",
    );
    for _ in 0..depth {
        next = pdf.stream(
            &format!(
                "/Type /XObject /Subtype /Form /BBox [0 0 10 10] \
                 /Resources << /XObject << /Next {next} >> >>"
            ),
            b"/Next Do",
        );
    }
    let page_content = pdf.stream("", b"/Fm1 Do");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /XObject << /Fm1 {next} >> >> /Contents {page_content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One PDF whose forms reference themselves and each other: the scan stops and names its bound.
#[must_use]
pub fn pdf_cyclic_forms() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let stream = |pdf: &mut PdfObjects, reference: &str, entries: &str, data: &[u8]| {
        let mut body = format!("<< /Length {} {entries} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        pdf.set(reference, body);
    };
    let pages = pdf.reserve();
    let self_form = pdf.reserve();
    stream(
        &mut pdf,
        &self_form,
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] \
             /Resources << /XObject << /Self {self_form} >> >>"
        ),
        b"/Self Do",
    );
    let first = pdf.reserve();
    let second = pdf.reserve();
    stream(
        &mut pdf,
        &first,
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] \
             /Resources << /XObject << /Next {second} >> >>"
        ),
        b"/Next Do",
    );
    stream(
        &mut pdf,
        &second,
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] \
             /Resources << /XObject << /Back {first} >> >>"
        ),
        b"/Back Do",
    );
    let mut kids = Vec::new();
    for form in [&self_form, &first] {
        let content = pdf.stream("", b"/Fm1 Do");
        let page = pdf.reserve();
        pdf.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
                 /Resources << /XObject << /Fm1 {form} >> >> /Contents {content} >>"
            ),
        );
        kids.push(page);
    }
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One PDF whose shading color space nests past the scan's depth bound: the scan stops and names
/// its bound.
#[must_use]
pub fn pdf_deep_color_space() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let depth = crate::vocabulary::vocabulary().render.pdf_scan_depth_max + 2;
    let mut color_space = String::from("/DeviceGray");
    for _ in 0..depth {
        color_space = format!("[/Indexed {color_space} 0 <00>]");
    }
    let shading = pdf.push(format!(
        "<< /ShadingType 2 /ColorSpace {color_space} /Coords [0 0 100 0] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >>"
    ));
    let content = pdf.stream("", b"q /GS1 gs /Sh1 sh Q");
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /ExtGState << /GS1 << /ca 0.5 >> >> \
             /Shading << /Sh1 {shading} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page whose annotation dictionary states no `/Rect`: a mark with no geometry for an edit
/// to place.
#[must_use]
pub fn pdf_no_geometry() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream(
        "",
        b"BT /F1 18 Tf 72 760 Td (Annotation without geometry) Tj ET",
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let annotation = pdf.push(format!(
        "<< /Type /Annot /Subtype /Square /Contents (No rectangle) /P {page} >>"
    ));
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} \
             /Annots [{annotation}] >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// One A4 page drawing its own line with Helvetica — the third distinct document a merge names, so
/// the order its pages arrive in is judged.
#[must_use]
pub fn pdf_third() -> Vec<u8> {
    let mut pdf = PdfObjects::default();
    let font = pdf.push(PDF_FONT);
    let content = pdf.stream("", b"BT /F1 24 Tf 72 760 Td (Third document text) Tj ET");
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox {PDF_PAGE} \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

// ── negative inputs ─────────────────────────────────────────────────────────────────────────

/// A file with no bytes at all.
#[must_use]
pub fn empty_file() -> Vec<u8> {
    Vec::new()
}

/// A valid ZIP archive that holds no part.
#[must_use]
pub fn empty_zip() -> Vec<u8> {
    package(&[])
}

/// A ZIP archive that is no Office package: one text file.
#[must_use]
pub fn plain_archive() -> Vec<u8> {
    package(&[("readme.txt", b"this is not a document\n")])
}

/// A real Word package named as a PDF: the reading follows the content.
#[must_use]
pub fn renamed_docx() -> Vec<u8> {
    docx_basic()
}

/// A real workbook named as a Word package: the reading follows the content.
#[must_use]
pub fn claims_docx() -> Vec<u8> {
    xlsx_basic()
}

/// A real Word package named as no family at all.
#[must_use]
pub fn package_without_family() -> Vec<u8> {
    docx_basic()
}

/// The first half of [`docx_basic`]'s bytes: a package whose central directory is cut away.
#[must_use]
pub fn truncated_docx() -> Vec<u8> {
    let whole = docx_basic();
    whole[..whole.len() / 2].to_vec()
}

/// The first half of [`xlsx_basic`]'s bytes: a workbook package with no central directory.
#[must_use]
pub fn truncated_xlsx() -> Vec<u8> {
    let whole = xlsx_basic();
    whole[..whole.len() / 2].to_vec()
}

/// The first half of [`pptx_basic`]'s bytes: a presentation package with no central directory.
#[must_use]
pub fn truncated_pptx() -> Vec<u8> {
    let whole = pptx_basic();
    whole[..whole.len() / 2].to_vec()
}

/// A CFB container holding the two streams a genuinely encrypted OOXML package carries.
#[must_use]
pub fn encrypted_package() -> Vec<u8> {
    super::legacy_formats::encrypted_package()
}

// ── mutations ───────────────────────────────────────────────────────────────────────────────

/// The first `percent` per cent of `bytes`.
fn first_percent(bytes: &[u8], percent: usize) -> Vec<u8> {
    bytes[..bytes.len() * percent / 100].to_vec()
}

/// `bytes` with the byte at `index` set to zero.
fn zeroed_at(bytes: &[u8], index: usize) -> Vec<u8> {
    let mut mutated = bytes.to_vec();
    mutated[index] = 0;
    mutated
}

/// `bytes` with the byte at `index` flipped.
fn flipped_at(bytes: &[u8], index: usize) -> Vec<u8> {
    let mut mutated = bytes.to_vec();
    mutated[index] ^= 0xFF;
    mutated
}

/// `bytes` with its first `count` bytes replaced by zeros.
fn zeroed_front(bytes: &[u8], count: usize) -> Vec<u8> {
    let mut mutated = bytes.to_vec();
    let end = count.min(mutated.len());
    mutated[..end].fill(0);
    mutated
}

/// `bytes` without its last `count` bytes.
fn cut_tail(bytes: &[u8], count: usize) -> Vec<u8> {
    bytes[..bytes.len() - count].to_vec()
}

/// The offset of the first central-directory header in a ZIP, if any.
fn central_directory(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"PK\x01\x02")
}

fn basic_docx_truncated_10() -> Vec<u8> {
    first_percent(&docx_basic(), 10)
}
fn basic_docx_truncated_50() -> Vec<u8> {
    first_percent(&docx_basic(), 50)
}
fn basic_docx_truncated_90() -> Vec<u8> {
    first_percent(&docx_basic(), 90)
}
fn basic_docx_zeroed_middle() -> Vec<u8> {
    let bytes = docx_basic();
    let middle = bytes.len() / 2;
    zeroed_at(&bytes, middle)
}
fn basic_docx_zeroed_front() -> Vec<u8> {
    zeroed_front(&docx_basic(), 8)
}
fn basic_docx_flipped_directory() -> Vec<u8> {
    let bytes = docx_basic();
    let at = central_directory(&bytes).expect("the package writes a central directory");
    flipped_at(&bytes, at + 6)
}
fn basic_xlsx_truncated_50() -> Vec<u8> {
    first_percent(&xlsx_basic(), 50)
}
fn basic_xlsx_flipped_directory() -> Vec<u8> {
    let bytes = xlsx_basic();
    let at = central_directory(&bytes).expect("the package writes a central directory");
    flipped_at(&bytes, at + 6)
}
fn basic_pptx_truncated_50() -> Vec<u8> {
    first_percent(&pptx_basic(), 50)
}
fn basic_pdf_truncated_50() -> Vec<u8> {
    first_percent(&pdf_basic(), 50)
}
fn basic_pdf_zeroed_front() -> Vec<u8> {
    zeroed_front(&pdf_basic(), 8)
}
fn legacy_doc_cut_tail() -> Vec<u8> {
    cut_tail(&legacy_doc(), 4)
}
fn legacy_xls_cut_tail() -> Vec<u8> {
    cut_tail(&legacy_xls(), 4)
}
fn legacy_ppt_cut_tail() -> Vec<u8> {
    cut_tail(&legacy_ppt(), 4)
}

/// A fixed set of byte-level mutations over the generated documents: each is a pure function of the
/// document it names, so the comparison records what pdf-lib makes of exactly those bytes.
#[must_use]
pub fn mutations() -> Vec<super::Document> {
    use super::Document;
    vec![
        Document {
            name: "basic.docx.truncated-10",
            build: basic_docx_truncated_10,
        },
        Document {
            name: "basic.docx.truncated-50",
            build: basic_docx_truncated_50,
        },
        Document {
            name: "basic.docx.truncated-90",
            build: basic_docx_truncated_90,
        },
        Document {
            name: "basic.docx.zeroed-middle",
            build: basic_docx_zeroed_middle,
        },
        Document {
            name: "basic.docx.zeroed-front",
            build: basic_docx_zeroed_front,
        },
        Document {
            name: "basic.docx.flipped-directory",
            build: basic_docx_flipped_directory,
        },
        Document {
            name: "basic.xlsx.truncated-50",
            build: basic_xlsx_truncated_50,
        },
        Document {
            name: "basic.xlsx.flipped-directory",
            build: basic_xlsx_flipped_directory,
        },
        Document {
            name: "basic.pptx.truncated-50",
            build: basic_pptx_truncated_50,
        },
        Document {
            name: "basic.pdf.truncated-50",
            build: basic_pdf_truncated_50,
        },
        Document {
            name: "basic.pdf.zeroed-front",
            build: basic_pdf_zeroed_front,
        },
        Document {
            name: "legacy.doc.cut-tail",
            build: legacy_doc_cut_tail,
        },
        Document {
            name: "legacy.xls.cut-tail",
            build: legacy_xls_cut_tail,
        },
        Document {
            name: "legacy.ppt.cut-tail",
            build: legacy_ppt_cut_tail,
        },
    ]
}

/// A deck whose slides are each unreadable in one way: a missing slide part, a cut relationships
/// part, a missing notes part and a missing comments part.
#[must_use]
pub fn pptx_broken_deck() -> Vec<u8> {
    let presentation = format!(
        concat!(
            "{}<p:presentation {}>",
            "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>",
            "<p:sldIdLst>",
            r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
            r#"<p:sldId id="258" r:id="rId5"/><p:sldId id="259" r:id="rId6"/>"#,
            r#"<p:sldId id="260" r:id="rId7"/>"#,
            "</p:sldIdLst>",
            "<p:sldSz cx=\"9144000\" cy=\"5143500\"/>",
            "</p:presentation>",
        ),
        DECLARATION, PPTX_NAMESPACES,
    );
    let presentation_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>"#,
        r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide3.xml"/>"#,
        r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide4.xml"/>"#,
        r#"<Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide5.xml"/>"#,
        r#"</Relationships>"#,
    );
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>"#,
        r#"<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
        r#"<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>"#,
        r#"<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
        r#"<Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
        r#"<Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
        r#"<Override PartName="/ppt/slides/slide3.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
        r#"<Override PartName="/ppt/slides/slide4.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
        r#"<Override PartName="/ppt/slides/slide5.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
        r#"</Types>"#,
    );
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#,
        r#"</Relationships>"#,
    );
    let master_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let layout_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#,
        r#"</Relationships>"#,
    );
    let slide = pptx_slide(&pptx_text_shape(
        2,
        "Title",
        r#"<p:ph type="title"/>"#,
        "A broken slide",
    ));
    let notes_rels = pptx_slide_rels_with(
        false,
        &pptx_rel("rId3", "notesSlide", "../notesSlides/notesSlide3.xml"),
    );
    let comments_rels = pptx_slide_rels_with(
        false,
        &pptx_rel("rId3", "comments", "../comments/comment4.xml"),
    );
    package(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("ppt/presentation.xml", presentation.as_bytes()),
        (
            "ppt/_rels/presentation.xml.rels",
            presentation_rels.as_bytes(),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", PPTX_LAYOUT.as_bytes()),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            layout_rels.as_bytes(),
        ),
        ("ppt/slideMasters/slideMaster1.xml", PPTX_MASTER.as_bytes()),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            master_rels.as_bytes(),
        ),
        ("ppt/theme/theme1.xml", PPTX_THEME.as_bytes()),
        // Slide 1's part is not in the package at all.
        ("ppt/slides/slide2.xml", slide.as_bytes()),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            br#"<Relationships><Relationship Id="rId1""#,
        ),
        ("ppt/slides/slide3.xml", slide.as_bytes()),
        ("ppt/slides/_rels/slide3.xml.rels", notes_rels.as_bytes()),
        ("ppt/slides/slide4.xml", slide.as_bytes()),
        ("ppt/slides/_rels/slide4.xml.rels", comments_rels.as_bytes()),
        ("ppt/slides/slide5.xml", slide.as_bytes()),
        // Slide 5's relationship list is an error page: it parses, and is no list at all.
        ("ppt/slides/_rels/slide5.xml.rels", b"<html/>"),
    ])
}

/// A deck whose one slide part is present but not well-formed XML: a slide is never reported as
/// one the package does not hold when the part is there to be named.
#[must_use]
pub fn pptx_malformed_slide() -> Vec<u8> {
    let presentation = pptx_presentation_of(r#"<p:sldId id="256" r:id="rId3"/>"#, None, PPTX_SIZES);
    let presentation_rels = pptx_presentation_rels_of(&["slides/slide1.xml"], false);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml"],
        true,
        false,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    // `p:cSld` is closed by `p:spTree`, so the part is not well-formed XML.
    let slide = format!(
        "{DECLARATION}<p:sld {PPTX_NAMESPACES}><p:cSld><p:spTree></p:cSld></p:spTree></p:sld>"
    );
    parts.extend(pptx_slide_parts(
        "ppt/slides/slide1.xml",
        &slide,
        &pptx_slide_rels_with(false, ""),
    ));
    pptx_package_of(Some(&types), parts)
}

/// A deck whose one slide part holds, inside a `<a:t>` of its own, one byte that is not valid UTF-8
/// between two readable words: a text chunk runs to the next tag, so the byte stands in a run of its
/// own with the words in theirs, and the reading delivers the words around the hole and names the
/// hole with the part.
#[must_use]
pub fn pptx_undecodable_run() -> Vec<u8> {
    let presentation = pptx_presentation_of(r#"<p:sldId id="256" r:id="rId3"/>"#, None, PPTX_SIZES);
    let presentation_rels = pptx_presentation_rels_of(&["slides/slide1.xml"], false);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml"],
        true,
        false,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    let mut slide = format!(
        "{DECLARATION}<p:sld {PPTX_NAMESPACES}><p:cSld><p:spTree>{PPTX_EMPTY_TREE}\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Body\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr>\
         <p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p>\
         <a:r><a:rPr lang=\"en-US\"/><a:t xml:space=\"preserve\">Kept </a:t></a:r>\
         <a:r><a:rPr lang=\"en-US\"/><a:t>"
    )
    .into_bytes();
    slide.push(0xFF);
    slide.extend_from_slice(
        b"</a:t></a:r><a:r><a:rPr lang=\"en-US\"/><a:t xml:space=\"preserve\"> words</a:t></a:r>\
          </a:p></p:txBody></p:sp></p:spTree></p:cSld>\
          <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
    );
    parts.push(("ppt/slides/slide1.xml".to_owned(), slide));
    parts.push((
        pptx_rels_part("ppt/slides/slide1.xml"),
        pptx_slide_rels_with(false, "").into_bytes(),
    ));
    pptx_package_of(Some(&types), parts)
}

/// A one-page PDF whose only page has no area: the text is too short to keep, and the page cannot
/// be rendered, so it is reported as one the reading could not deliver.
#[must_use]
pub fn pdf_degenerate_page() -> Vec<u8> {
    single_page_pdf("/MediaBox [0 0 0 0]", b"BT /F1 12 Tf 0 0 Td (short) Tj ET")
}

/// A plain UTF-8 text file, which the reader decodes rather than parses.
#[must_use]
pub fn plain_text() -> Vec<u8> {
    b"A plain text document.\n".to_vec()
}

/// Bytes that are no document at all: every value from `0x00` to `0x3F` once, so the file is
/// neither a container's magic nor decodable text.
#[must_use]
pub fn unsupported_binary() -> Vec<u8> {
    (0u8..0x40).collect()
}

// ── docx: the edit corpus ───────────────────────────────────────────────────────────────────
//
// Every one is built from the same pieces a package needs — a content-type list, a root
// relationship list, the body and the parts the body points at — so a case can address the markup
// an edit has to respect.

/// The content type of the macro project a `.docm` carries, and of the signature part beside it.
const DOCX_VBA_TYPE: &str = "application/vnd.ms-office.vbaProject";
const DOCX_SIGNATURE_TYPE: &str = "application/vnd.openxmlformats-package.digital-signature-origin";

/// The combined edit input's body: a heading a table of contents lists, plain and styled runs, a
/// fragment spanning two differently formatted runs, a tab between two runs, a list item, a field
/// with a cached result, a page break, a paragraph ending a section, a text box, a comment, tracked
/// changes, a bookmark, a link, a table, a table-of-contents field and a picture.
fn docx_edit_body() -> String {
    concat!(
        r#"<w:p><w:bookmarkStart w:id="1" w:name="_Toc1001"/><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Chapter one</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Alpha paragraph one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:rStyle w:val="Strong"/></w:rPr>"#,
        r#"<w:t xml:space="preserve">Beta paragraph two</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Gamma</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve"> paragraph three</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Delta</w:t></w:r><w:r><w:tab/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve">paragraph four</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Epsilon list item</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="ListParagraph"/></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Sigma styled list</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Zeta </w:t></w:r>"#,
        r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t xml:space="preserve">Page seven</w:t></w:r></w:fldSimple>"#,
        r#"<w:r><w:t xml:space="preserve"> end</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Eta page</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Theta section</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:pict><w:txbxContent><w:p><w:r>"#,
        r#"<w:t xml:space="preserve">Iota text box</w:t></w:r></w:p></w:txbxContent></w:pict></w:r></w:p>"#,
        r#"<w:p><w:commentRangeStart w:id="1"/><w:r><w:t xml:space="preserve">Kappa commented</w:t></w:r>"#,
        r#"<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#,
        r#"<w:p><w:ins w:id="1" w:author="Anna"><w:r><w:t xml:space="preserve">Lambda inserted</w:t></w:r></w:ins>"#,
        r#"<w:del w:id="2" w:author="Anna"><w:r><w:delText xml:space="preserve">Mu deleted</w:delText></w:r></w:del></w:p>"#,
        r#"<w:p><w:bookmarkStart w:id="2" w:name="mark"/><w:r><w:t xml:space="preserve">Nu bookmarked</w:t></w:r>"#,
        r#"<w:bookmarkEnd w:id="2"/><w:hyperlink r:id="rId8">"#,
        r#"<w:r><w:t xml:space="preserve"> Xi linked</w:t></w:r></w:hyperlink></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Omicron noted</w:t></w:r>"#,
        r#"<w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Pi noted</w:t></w:r>"#,
        r#"<w:r><w:endnoteReference w:id="1"/></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="4675"/><w:gridCol w:w="4675"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Header A</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Header B</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Cell A</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Cell B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> TOC \h \o "1-3" </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve">Contents entry</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="38100" cy="19050"/>"#,
        r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
        r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Picture 1"/><pic:cNvPicPr/></pic:nvPicPr>"#,
        r#"<pic:blipFill><a:blip r:embed="rId7"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
        r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="38100" cy="19050"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
        r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId3"/>"#,
        r#"<w:footerReference w:type="default" r:id="rId4"/>"#,
        r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" "#,
        r#"w:header="709" w:footer="709" w:gutter="0"/></w:sectPr>"#,
    )
    .to_string()
}

/// The styles part the combined edit input and its copies carry: two headings, a character style,
/// a paragraph style of its own and a paragraph style that numbers what takes it.
const DOCX_EDIT_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:styleId="Normal" w:default="1"><w:name w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/>"#,
    r#"<w:basedOn w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/>"#,
    r#"<w:basedOn w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="CustomBody"><w:name w:val="Custom Body"/>"#,
    r#"<w:basedOn w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/>"#,
    r#"<w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/></w:style>"#,
    r#"<w:style w:type="character" w:styleId="Emphasis"><w:name w:val="Emphasis"/></w:style>"#,
    r#"</w:styles>"#,
);

/// The numbering part the combined edit input carries: one bullet definition at level 0 only, so a
/// list at a deeper level has a definition allocated for it.
const DOCX_EDIT_NUMBERING: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/>"#,
    r#"<w:numFmt w:val="bullet"/><w:lvlText w:val="&#9679;"/><w:lvlJc w:val="left"/></w:lvl></w:abstractNum>"#,
    r#"<w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#,
);

/// A story part holding one paragraph with `text`: a header or a footer.
fn docx_story_part(root: &str, text: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:{root} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:{root}>"#,
        ),
        root = root,
        text = text,
    )
}

/// The comments part the combined edit input carries: one comment, with a tracked deletion of its
/// own so a fragment only that revision holds is named as the comment's revised text.
const DOCX_EDIT_COMMENTS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:comment w:id="1"><w:p><w:r><w:t xml:space="preserve">Comment text here</w:t></w:r></w:p>"#,
    r#"<w:p><w:del w:id="3" w:author="Anna"><w:r>"#,
    r#"<w:delText xml:space="preserve">Old comment words</w:delText></w:r></w:del></w:p></w:comment>"#,
    r#"</w:comments>"#,
);

/// A note part holding one note with `text`: a footnote, an endnote or a comment.
fn docx_note_part(root: &str, child: &str, text: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:{root} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:{child} w:id="1"><w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:{child}>"#,
            r#"</w:{root}>"#,
        ),
        root = root,
        child = child,
        text = text,
    )
}

/// A Word document with `body`, the combined edit input's parts, and `extra` parts beside them.
fn docx_edit_package(body: &str, extra: &[(&str, &[u8])], settings: bool, signed: bool) -> Vec<u8> {
    let mut entries: Vec<(&str, &str, &str)> = vec![
        ("rId1", "styles", "styles.xml"),
        ("rId2", "numbering", "numbering.xml"),
        ("rId3", "header", "header1.xml"),
        ("rId4", "footer", "footer1.xml"),
        ("rId5", "footnotes", "footnotes.xml"),
        ("rId6", "endnotes", "endnotes.xml"),
        ("rId7", "image", "media/image1.png"),
        ("rId8", "hyperlink", "https://example.invalid/doc"),
        ("rId10", "comments", "comments.xml"),
    ];
    if settings {
        entries.push(("rId9", "settings", "settings.xml"));
    }
    let rels = docx_rels(&entries);
    let mut overrides = vec![
        ("/word/styles.xml", DOCX_STYLES_TYPE),
        ("/word/numbering.xml", DOCX_NUMBERING_TYPE),
        ("/word/header1.xml", DOCX_HEADER_TYPE),
        ("/word/footer1.xml", DOCX_FOOTER_TYPE),
        ("/word/footnotes.xml", DOCX_FOOTNOTES_TYPE),
        ("/word/endnotes.xml", DOCX_ENDNOTES_TYPE),
        ("/word/comments.xml", DOCX_COMMENTS_TYPE),
    ];
    if settings {
        overrides.push((
            "/word/settings.xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml",
        ));
    }
    if signed {
        overrides.push(("/word/vbaProject.bin", DOCX_VBA_TYPE));
        overrides.push(("/_xmlsignatures/sig1.xml", DOCX_SIGNATURE_TYPE));
    }
    let content_types = docx_content_types(&[("png", "image/png")], &overrides);
    let mut parts: Vec<(String, Vec<u8>)> = vec![
        (
            "word/styles.xml".to_string(),
            DOCX_EDIT_STYLES.as_bytes().to_vec(),
        ),
        (
            "word/numbering.xml".to_string(),
            DOCX_EDIT_NUMBERING.as_bytes().to_vec(),
        ),
        (
            "word/header1.xml".to_string(),
            docx_story_part("hdr", "Header text here").into_bytes(),
        ),
        (
            "word/footer1.xml".to_string(),
            docx_story_part("ftr", "Footer text here").into_bytes(),
        ),
        (
            "word/footnotes.xml".to_string(),
            docx_note_part("footnotes", "footnote", "Footnote text here").into_bytes(),
        ),
        (
            "word/endnotes.xml".to_string(),
            docx_note_part("endnotes", "endnote", "Endnote text here").into_bytes(),
        ),
        (
            "word/comments.xml".to_string(),
            DOCX_EDIT_COMMENTS.as_bytes().to_vec(),
        ),
        ("word/media/image1.png".to_string(), png()),
    ];
    if settings {
        parts.push((
            "word/settings.xml".to_string(),
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
                r#"<w:trackRevisions/></w:settings>"#,
            )
            .as_bytes()
            .to_vec(),
        ));
    }
    if signed {
        parts.push(("word/vbaProject.bin".to_string(), b"macro project".to_vec()));
        parts.push((
            "_xmlsignatures/sig1.xml".to_string(),
            b"<?xml version=\"1.0\"?><Signature/>".to_vec(),
        ));
    }
    for (name, bytes) in extra {
        parts.push(((*name).to_string(), bytes.to_vec()));
    }
    let borrowed: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    docx_package_around(body, DOCX_NAMESPACES, &rels, &content_types, &borrowed)
}

/// The combined Word edit input: every kind of markup an edit has to respect, in one document.
#[must_use]
pub fn docx_edit() -> Vec<u8> {
    docx_edit_package(&docx_edit_body(), &[], false, false)
}

/// The combined edit input with revisions tracking switched on in its settings part.
#[must_use]
pub fn docx_edit_revisions() -> Vec<u8> {
    docx_edit_package(&docx_edit_body(), &[], true, false)
}

/// The combined edit input with a macro project and a signature part, saved as a `.docm`.
#[must_use]
pub fn docx_edit_macro() -> Vec<u8> {
    docx_edit_package(&docx_edit_body(), &[], false, true)
}

/// A document written in the strict WordprocessingML dialect: the strict namespace on every part,
/// a strict relationship list, and an indent already stated with the strict edge attributes.
#[must_use]
pub fn docx_strict() -> Vec<u8> {
    const STRICT_W: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
    const STRICT_R: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
    let namespaces = format!(r#"xmlns:w="{STRICT_W}" xmlns:r="{STRICT_R}""#);
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Strict heading</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:ind w:start="200" w:end="100"/></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Strict alpha</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Strict beta</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    let rels = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="{STRICT_R}/styles" Target="styles.xml"/>"#,
            r#"<Relationship Id="rId2" Type="{STRICT_R}/numbering" Target="numbering.xml"/>"#,
            r#"</Relationships>"#,
        ),
        STRICT_R = STRICT_R,
    );
    let styles = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:styles xmlns:w="{STRICT_W}">"#,
            r#"<w:style w:type="paragraph" w:styleId="Normal" w:default="1"><w:name w:val="Normal"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style>"#,
            r#"</w:styles>"#,
        ),
        STRICT_W = STRICT_W,
    );
    let numbering = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:numbering xmlns:w="{STRICT_W}">"#,
            r#"<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/>"#,
            r#"<w:numFmt w:val="bullet"/><w:lvlText w:val="&#9679;"/><w:lvlJc w:val="start"/></w:lvl></w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#,
        ),
        STRICT_W = STRICT_W,
    );
    let content_types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/numbering.xml", DOCX_NUMBERING_TYPE),
        ],
    );
    docx_package_around(
        body,
        &namespaces,
        &rels,
        &content_types,
        &[
            ("word/styles.xml", styles.as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
        ],
    )
}

/// A document whose body holds an anchor paragraph and a table at the writing action's own column
/// bound, on a page wide enough to hold it: the input an `add_table` at that bound lands on.
#[must_use]
pub fn docx_columns() -> Vec<u8> {
    let mut table =
        String::from(r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>"#);
    for _ in 0..63 {
        table.push_str(r#"<w:gridCol w:w="350"/>"#);
    }
    table.push_str("</w:tblGrid><w:tr>");
    for column in 0..63 {
        table.push_str(&format!(
            r#"<w:tc><w:p><w:r><w:t xml:space="preserve">Bound {column}</w:t></w:r></w:p></w:tc>"#
        ));
    }
    table.push_str("</w:tr></w:tbl>");
    let body = format!(
        r#"<w:p><w:r><w:t xml:space="preserve">Columns anchor</w:t></w:r></w:p>{table}<w:sectPr><w:pgSz w:w="23811" w:h="16838" w:orient="landscape"/><w:pgMar w:top="709" w:right="709" w:bottom="709" w:left="709"/></w:sectPr>"#,
        table = table,
    );
    let content_types = docx_content_types(&[], &[]);
    docx_package_around(&body, DOCX_NAMESPACES, &docx_rels(&[]), &content_types, &[])
}

/// A document whose markup a call reaches beyond what it names: a run holding its text and a page
/// break together, and a paragraph holding its text beside a text box whose own paragraph ends a
/// section.
#[must_use]
pub fn docx_breaks() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Eta break text</w:t><w:br w:type="page"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Alpha box holder</w:t></w:r>"#,
        r#"<w:r><w:pict><w:txbxContent><w:p><w:pPr>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#,
        r#"</w:pPr><w:r><w:t xml:space="preserve">Beta boxed</w:t></w:r></w:p>"#,
        r#"</w:txbxContent></w:pict></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    let content_types = docx_content_types(&[], &[]);
    docx_package_around(body, DOCX_NAMESPACES, &docx_rels(&[]), &content_types, &[])
}

/// A document whose own markup is broken in the two places a call writes into that one part can state
/// apart: a paragraph whose `<w:pPr>` is opened and never closed, and a numbering part whose
/// `<w:numbering>` root is — the shapes a call refuses rather than splicing a second element into a
/// place no reader resolves. A run's own `<w:rPr>` opened and never closed is [`docx_run_properties_unclosed`],
/// because a part's reader stops at the first fault it finds and a body stating both would only ever
/// report the first.
#[must_use]
pub fn docx_broken() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:r><w:t xml:space="preserve">Alpha open properties</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Gamma list target</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    let numbering = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    );
    let rels = docx_rels(&[("rId1", "numbering", "numbering.xml")]);
    let content_types = docx_content_types(&[], &[("/word/numbering.xml", DOCX_NUMBERING_TYPE)]);
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &content_types,
        &[("word/numbering.xml", numbering.as_bytes())],
    )
}

/// A document whose run holds `<w:rPr>` opened and never closed: the shape a call that formats text
/// refuses rather than splicing a second property beside a run's own.
#[must_use]
pub fn docx_run_properties_unclosed() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:t xml:space="preserve">Beta open run</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word document whose body is well-formed but whose numbering part is not: the part's root is
/// opened and never closed, so a call that must write a list there refuses by naming the part.
#[must_use]
pub fn docx_numbering_root_unclosed() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Gamma list target</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    let numbering = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    );
    let rels = docx_rels(&[("rId1", "numbering", "numbering.xml")]);
    let content_types = docx_content_types(&[], &[("/word/numbering.xml", DOCX_NUMBERING_TYPE)]);
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &content_types,
        &[("word/numbering.xml", numbering.as_bytes())],
    )
}

/// A Word document whose only word is wider than the narrow column its indents leave: the renderer
/// clips it at the column's edge while the line keeps the word, and reports no loss.
#[must_use]
pub fn docx_clipped_word() -> Vec<u8> {
    docx_package(
        r#"<w:p><w:pPr><w:ind w:left="4000" w:right="4106"/></w:pPr><w:r><w:t>pneumonoultramicroscopicsilicovolcanoconiosis</w:t></w:r></w:p>"#,
        None,
    )
}

/// A Word document whose list level states a cardinal-text format, which needs a language rule this
/// engine lacks: its marker is drawn as decimal and named.
#[must_use]
pub fn docx_numbering_fallback() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Cardinal item</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr>"#,
    );
    let numbering = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/>"#,
        r#"<w:numFmt w:val="cardinalText"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#,
    );
    let rels = docx_rels(&[("rId1", "numbering", "numbering.xml")]);
    let content_types = docx_content_types(&[], &[("/word/numbering.xml", DOCX_NUMBERING_TYPE)]);
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &content_types,
        &[("word/numbering.xml", numbering.as_bytes())],
    )
}

/// A deck whose text body asks to shrink on overflow (`a:normAutofit` with no stored scale): the
/// renderer draws the stated size and names that it could not compute a scale.
#[must_use]
pub fn pptx_autofit_without_scale() -> Vec<u8> {
    let shapes = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Fit"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>"#,
        r#"<p:spPr><a:xfrm><a:off x="838200" y="838200"/><a:ext cx="1828800" cy="914400"/></a:xfrm></p:spPr>"#,
        r#"<p:txBody><a:bodyPr wrap="square"><a:normAutofit/></a:bodyPr><a:lstStyle/>"#,
        r#"<a:p><a:r><a:rPr lang="en-US" sz="3200"/><a:t>This text is far too long to fit the small frame on the slide in one or two lines.</a:t></a:r></a:p>"#,
        r#"</p:txBody></p:sp>"#,
    );
    pptx_package(&[pptx_slide(shapes)], None)
}

/// A Word document whose paragraph is justified over several lines: every line but the last is
/// stretched to both edges.
#[must_use]
pub fn docx_justified() -> Vec<u8> {
    let text = "Justified text stretches every line but its last one to both edges of the column, so this paragraph fills several lines and the spaces between its words are widened to reach each edge. ".repeat(3);
    docx_fill_body(&format!(
        r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
    ))
}

/// A Word document whose two-column section runs over more than one page, so the last page balances
/// its columns and no line spills onto a page of its own.
#[must_use]
pub fn docx_columns_paginated() -> Vec<u8> {
    let text = "alpha beta gamma delta ".repeat(357);
    docx_fill_body(&format!(
        concat!(
            r#"<w:p><w:pPr><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/>"#,
            r#"<w:sz w:val="22"/></w:rPr></w:pPr><w:r><w:rPr>"#,
            r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/>"#,
            r#"</w:rPr><w:t>{text}</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#,
            r#" w:header="708" w:footer="708"/>"#,
            r#"<w:cols w:num="2" w:space="720" w:sep="1"/></w:sectPr>"#,
        ),
        text = text,
    ))
}

/// A Word document stating a run taller than any page: the size is drawn at the page's height and
/// named rather than drawn off the page.
#[must_use]
pub fn docx_giant_font() -> Vec<u8> {
    docx_fill_body(r#"<w:p><w:r><w:rPr><w:sz w:val="2000000"/></w:rPr><w:t>Tall</w:t></w:r></w:p>"#)
}

/// A Word document stating more tabs in one paragraph than a paragraph may hold: the rest are not
/// drawn, and the page says so.
#[must_use]
pub fn docx_many_tabs() -> Vec<u8> {
    let mut tabs = String::new();
    for _ in 0..80 {
        tabs.push_str("<w:tab/>");
    }
    docx_fill_body(&format!(r#"<w:p><w:r>{tabs}<w:t>End</w:t></w:r></w:p>"#))
}

/// A workbook stating a margin wider than any page: the page's own margins are drawn, and the
/// answer says so.
#[must_use]
pub fn xlsx_absurd_margins() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<pageMargins left="1e308" right="1e308" top="0.7" bottom="0.7"/>"#,
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// A document whose root states no `<w:body>` at all: nothing to append a paragraph to and nothing
/// to place a block after.
#[must_use]
pub fn docx_bodyless() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document {DOCX_NAMESPACES}><w:background w:color=\"FFFFFF\"/></w:document>"
    );
    let content_types = docx_content_types(&[], &[]);
    docx_package_of(&document, &docx_rels(&[]), &content_types, &[])
}

// ── legacy containers ────────────────────────────────────────────────────────────────────────

/// A `.doc` with one body paragraph and one footnote: a CFB container around a Word FIB and its
/// CLX piece table.
#[must_use]
pub fn legacy_doc() -> Vec<u8> {
    super::legacy_formats::doc("Legacy Word body text", "Legacy footnote")
}

/// A `.xls` with one sheet holding a Unicode string and a number: a BIFF workbook in a CFB.
#[must_use]
pub fn legacy_xls() -> Vec<u8> {
    super::legacy_formats::xls("Привет")
}

/// A `.ppt` with one slide and its notes: a PowerPoint stream and a user-edit stream in a CFB.
#[must_use]
pub fn legacy_ppt() -> Vec<u8> {
    super::legacy_formats::ppt("Legacy slide title", "Legacy note")
}

/// A `.doc` whose text is cut short: its stream declares more bytes than it holds.
#[must_use]
pub fn legacy_doc_cut() -> Vec<u8> {
    super::legacy_formats::doc_cut("Legacy Word body text")
}

/// A `.doc` with a header story, an endnote story and a comment story.
#[must_use]
pub fn legacy_doc_stories() -> Vec<u8> {
    use super::legacy_formats::Story;
    super::legacy_formats::doc_stories(
        "Story body text",
        &[
            (Story::Footnote, "A footnote"),
            (Story::Header, "A running header"),
            (Story::Endnote, "An endnote"),
            (Story::Comment, "A comment"),
        ],
    )
}

/// A `.doc` whose `wIdent` marks Word 6.0/95.
#[must_use]
pub fn legacy_doc_old_version() -> Vec<u8> {
    super::legacy_formats::doc_old_version()
}

/// A `.doc` whose identifier no Word version uses: the reader calls it corrupt.
#[must_use]
pub fn legacy_doc_corrupt() -> Vec<u8> {
    super::legacy_formats::doc_corrupt()
}

/// A `.xls` whose text is cut short: its Workbook stream declares more bytes than it holds.
#[must_use]
pub fn legacy_xls_cut() -> Vec<u8> {
    super::legacy_formats::xls_cut("Привет")
}

/// A CFB container with no `Workbook` stream, named `.xls`: the reader's corrupt verdict
/// for that family.
#[must_use]
pub fn legacy_xls_corrupt() -> Vec<u8> {
    super::legacy_formats::xls_corrupt()
}

/// A `.xls` whose second sheet is a chart sheet carrying chart text.
#[must_use]
pub fn legacy_xls_chart_sheet() -> Vec<u8> {
    super::legacy_formats::xls_chart_sheet("Привет")
}

/// A `.ppt` whose text is cut short: its PowerPoint Document stream declares more bytes than it
/// holds.
#[must_use]
pub fn legacy_ppt_cut() -> Vec<u8> {
    super::legacy_formats::ppt_cut("Legacy slide title")
}

/// A `.ppt` whose one slide carries speaker notes.
#[must_use]
pub fn legacy_ppt_notes() -> Vec<u8> {
    super::legacy_formats::ppt("Notes slide title", "Speaker note text")
}

/// A CFB container with no `PowerPoint Document` stream, named `.ppt`: the reader's corrupt
/// verdict for that family.
#[must_use]
pub fn legacy_ppt_corrupt() -> Vec<u8> {
    super::legacy_formats::ppt_corrupt()
}

// ── fill_template ────────────────────────────────────────────────────────────────────────────
// A fill renders the parts docxtemplater recognizes and carries every other part through
// untouched. The samples below state one thing each: which part families a Word sample has the
// fill reach, which tag kinds it reads, what it refuses, and what a deck does differently.

/// The content type of a Word settings part: a common part a fill renders, whose text it reads
/// only where the part holds a text element of the WordprocessingML kind.
const DOCX_SETTINGS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
/// The content type of a package's core properties.
const DOCX_CORE_TYPE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
/// The content type of a Word package's application properties.
const DOCX_APP_TYPE: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
/// The content type of a Word package's custom properties.
const DOCX_CUSTOM_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.custom-properties+xml";
/// The content type of a diagram's data part.
const DOCX_DIAGRAM_DATA_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml";
/// The content type of a diagram's drawing part.
const DOCX_DIAGRAM_DRAWING_TYPE: &str = "application/vnd.ms-office.drawingml.diagramDrawing+xml";
/// The content type of a Word document's main part — the one `docx_content_types` states, named
/// here for the samples that must declare it on a part the package does not hold.
const DOCX_MAIN_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
/// The content type of a macro-enabled Word document's main part.
const DOCX_MACRO_MAIN_TYPE: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";
/// The content type of a Word template's main part.
const DOCX_TEMPLATE_MAIN_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
/// The content type of a macro-enabled presentation's main part.
const PPTX_MACRO_MAIN_TYPE: &str =
    "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml";
/// The content type of a deck's macro project.
const PPTX_VBA_TYPE: &str = "application/vnd.ms-office.vbaProject";

/// One Word body paragraph holding `text` in a single run: the shape a fill case's placeholder is
/// written in, so the difference a case shows is the value's and never the markup's.
fn fill_paragraph(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

/// A Word package whose whole body is `body` and which holds no part beside the body: the smallest
/// sample a fill reads, and the one every Word fill case that needs one story starts from.
pub fn docx_fill_body(body: &str) -> Vec<u8> {
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word document whose runs name a mapped symbol, an unknown symbol and a symbol-face bullet
/// list: the mapped slot draws its character, the unknown slot is bracketed, and the bullet level
/// states the face its marker is drawn in.
#[must_use]
pub fn docx_symbols() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> Task one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FF"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> Unknown</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
        r#"<w:r><w:t>Symbol bullet</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    docx_symbol_document(body, "ü", false)
}

/// A Word document whose runs draw mapped legacy symbols beside ordinary text, with a symbol-face
/// bullet whose level text is the Wingdings check-mark slot.
#[must_use]
pub fn docx_symbol_runs() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> Task one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> Task two</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Symbol" w:char="F061"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> alpha</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
        r#"<w:r><w:t>Symbol bullet</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/></w:sectPr>"#,
    );
    docx_symbol_document(body, "&#xF0FC;", true)
}

/// A symbol document's body with a bullet level whose text is `lvl_text`, and the shared styles part
/// when `styles` asks for it.
fn docx_symbol_document(body: &str, lvl_text: &str, styles: bool) -> Vec<u8> {
    let numbering = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/>"#,
            r#"<w:numFmt w:val="bullet"/><w:lvlText w:val="{}"/><w:lvlJc w:val="left"/>"#,
            r#"<w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr></w:lvl>"#,
            r#"</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        ),
        lvl_text,
    );
    let mut rels = vec![("rId1", "numbering", "numbering.xml")];
    let mut content_types = vec![("/word/numbering.xml", DOCX_NUMBERING_TYPE)];
    let mut parts: Vec<(&str, &[u8])> = vec![("word/numbering.xml", numbering.as_bytes())];
    if styles {
        rels.push(("rId2", "styles", "styles.xml"));
        content_types.push(("/word/styles.xml", DOCX_STYLES_TYPE));
        parts.push(("word/styles.xml", DOCX_STYLES.as_bytes()));
    }
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&rels),
        &docx_content_types(&[], &content_types),
        &parts,
    )
}

/// The words and formatting every prefix fixture states: two paragraphs, one centred and indented
/// and one with a bold, larger run, so a fixture that loses an attribute draws a different page.
const PREFIX_BODY: &str = concat!(
    r#"<w:p><w:pPr><w:jc w:val="center"/><w:ind w:left="720" w:right="180"/></w:pPr>"#,
    r#"<w:r><w:rPr><w:b/><w:sz w:val="32"/></w:rPr><w:t xml:space="preserve">Same words, another prefix</w:t></w:r></w:p>"#,
    r#"<w:p><w:r><w:t>Second paragraph</w:t></w:r></w:p>"#,
);

/// The transitional wordprocessingml and relationship namespaces the fixtures state.
const PREFIX_WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const PREFIX_REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The conventional twin of the prefix fixtures: the same words and formatting, spelled the way the
/// writer spells them.
#[must_use]
pub fn docx_prefix_conventional() -> Vec<u8> {
    docx_fill_body(PREFIX_BODY)
}

/// The same document the conventional fixture states, with every prefix renamed: a legal package a
/// prefix-matching reader would read as holding nothing.
#[must_use]
pub fn docx_prefix_renamed() -> Vec<u8> {
    let body = PREFIX_BODY.replace("w:", "q:");
    let document = format!(
        "{DECLARATION}<q:document xmlns:q=\"{PREFIX_WORD_NS}\" xmlns:s=\"{PREFIX_REL_NS}\"><q:body>{body}</q:body></q:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// The same document spelled with the default namespace: no prefix at all, which is the case a
/// prefix-stripping reader is most likely to miss.
#[must_use]
pub fn docx_prefix_default() -> Vec<u8> {
    // Only the elements move to the default namespace: an attribute with no prefix is in no
    // namespace at all, so an OOXML attribute keeps its own `w:` prefix.
    let body = PREFIX_BODY.replace("<w:", "<").replace("</w:", "</");
    let document = format!(
        "{DECLARATION}<document xmlns=\"{PREFIX_WORD_NS}\" xmlns:w=\"{PREFIX_WORD_NS}\"><body>{body}</body></document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// The same document in the strict spelling: the conventional prefixes, the strict namespaces, and
/// the strict spelling of an indent (`w:start`/`w:end` where the transitional one says
/// `w:left`/`w:right`).
#[must_use]
pub fn docx_prefix_strict() -> Vec<u8> {
    let body = PREFIX_BODY
        .replace("w:left", "w:start")
        .replace("w:right", "w:end");
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"http://purl.oclc.org/ooxml/wordprocessingml/main\" xmlns:r=\"http://purl.oclc.org/ooxml/officeDocument/relationships\"><w:body>{body}</w:body></w:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// The prefixes [`rename_namespaces`] renames, and the ones it renames them to: no producer writes
/// `q:`, `b:`, `z:` or `s:` for these vocabularies.
const RENAMED: [(&str, &str); 4] = [("w", "q"), ("a", "b"), ("p", "z"), ("r", "s")];

/// `archive_bytes` with `map` applied to every part, by name: the one walk the fixtures take when
/// they state a package differently while saying the same thing.
fn map_parts(archive_bytes: Vec<u8>, mut map: impl FnMut(&str, Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(archive_bytes)).expect("a package is a ZIP archive");
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .expect("an entry the archive states");
        let name = entry
            .name()
            .expect("an entry the archive names")
            .into_owned();
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .expect("an entry the archive holds");
        let mapped = map(&name, bytes);
        parts.push((name, mapped));
    }
    let entries: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    package(&entries)
}

/// `package` with every namespace it spells spelled by another prefix, in every element name,
/// attribute name and declaration of every part. The package says exactly what it said, which is the
/// case a reader that matches a prefix rather than a namespace reads as holding nothing.
fn prefixes_renamed(archive_bytes: Vec<u8>) -> Vec<u8> {
    map_parts(archive_bytes, |name, bytes| {
        // Every markup part, including the package's own `.rels`, whose name a `Path` reads as no
        // extension at all.
        let renamed = if name.ends_with(".xml") || name.ends_with(".rels") {
            std::str::from_utf8(&bytes)
                .ok()
                .map(|text| rename_namespaces(text).into_bytes())
        } else {
            None
        };
        renamed.unwrap_or(bytes)
    })
}

/// `package` with the part `name` cut inside its last tag: the bytes stop at the `<` that would close
/// it, the shape a writer that stopped mid-write leaves.
fn cut_part(archive_bytes: Vec<u8>, name: &str) -> Vec<u8> {
    map_parts(archive_bytes, |part, bytes| {
        if part != name {
            return bytes;
        }
        let text = String::from_utf8(bytes).expect("a part is markup");
        let cut = text.rfind("</").expect("the part closes its root");
        text.as_bytes()[..cut + 1].to_vec()
    })
}

/// The package with the part `name` cut inside its root start tag, before that element opens: the
/// part states no element at all, so nothing of it can be delivered.
fn cut_part_before_root(archive_bytes: Vec<u8>, name: &str) -> Vec<u8> {
    map_parts(archive_bytes, |part, bytes| {
        if part != name {
            return bytes;
        }
        let text = String::from_utf8(bytes).expect("a part is markup");
        // The bytes stop inside the root's start tag, where the element's name ends.
        let open = text
            .match_indices('<')
            .find(|(_, rest)| !rest.starts_with('?') && !rest.starts_with('!'))
            .map(|(at, _)| at)
            .expect("a part states a root element");
        let name_end = text[open..]
            .find(|character: char| character.is_ascii_whitespace() || character == '>')
            .expect("the root's name ends");
        text.as_bytes()[..open + name_end].to_vec()
    })
}

/// `text` with every namespace it spells spelled by another prefix: each prefix it declares renamed,
/// and a part that spells a vocabulary with the default declaration rewritten to a prefix.
fn rename_namespaces(text: &str) -> String {
    default_prefixed(&renamed_prefixes(text, &RENAMED))
}

/// The prefix [`rename_namespaces`] spells a part's default namespace with.
const DEFAULT_RENAMED: &str = "d";

/// `text` with the elements it states under its root's default declaration rewritten to
/// [`DEFAULT_RENAMED`]: the case a reader that matches a prefix rather than a namespace reads as
/// holding nothing, in the spelling that has no prefix to match at all. The fixture parts never
/// redeclare their default, so the root's declaration is the whole of it.
fn default_prefixed(text: &str) -> String {
    let Some(declaration) = text.find("xmlns=\"") else {
        return text.to_owned();
    };
    let start = declaration + "xmlns=\"".len();
    let Some(length) = text[start..].find('"') else {
        return text.to_owned();
    };
    let uri = &text[start..start + length];
    let names = regex::Regex::new(r"<(/?)([A-Za-z_][\w.\-]*)([\s/>])")
        .expect("an element name is one pattern");
    let out = names
        .replace_all(text, format!("<${{1}}{DEFAULT_RENAMED}:${{2}}${{3}}"))
        .into_owned();
    out.replacen(
        &format!("xmlns=\"{uri}\""),
        &format!("xmlns:{DEFAULT_RENAMED}=\"{uri}\""),
        1,
    )
}

/// `text` with each prefix in `renamed` spelled by its new name wherever it names an element, an
/// attribute or a declaration — after `<`, `</`, `xmlns:` or the space before an attribute. No
/// fixture's text holds such a run, so only names are renamed.
fn renamed_prefixes(text: &str, renamed: &[(&str, &str)]) -> String {
    let mut out = text.to_owned();
    for (old, new) in renamed {
        // A name states its prefix before `:`, a declaration before `=`. Only a prefixed name is
        // rewritten: a one-letter attribute in no namespace (`r="A1"`) has no prefix to rename.
        for (pattern, replacement) in [
            (format!(r"(<(?:/)?|\s){old}:"), format!("${{1}}{new}:")),
            (format!(r"xmlns:{old}="), format!("xmlns:{new}=")),
        ] {
            out = regex::Regex::new(&pattern)
                .expect("a prefix names one pattern")
                .replace_all(&out, replacement.as_str())
                .into_owned();
        }
    }
    out
}

/// The deck `pptx_basic` states, with every prefix renamed: a legal package a prefix-matching reader
/// would read as holding no slides.
#[must_use]
pub fn pptx_prefix_renamed() -> Vec<u8> {
    prefixes_renamed(pptx_basic())
}

/// The deck `pptx_basic` states, with its own relationships cut short inside their closing tag: the
/// part states every entry up to the cut, and nothing after it.
#[must_use]
pub fn pptx_cut_relationships() -> Vec<u8> {
    cut_part(pptx_basic(), "ppt/_rels/presentation.xml.rels")
}

/// The deck `pptx_basic` states, with its presentation's relationship list cut inside its root start
/// tag, before `<Relationships>` opens: the list states no entry, so the conventionally numbered
/// slide parts are the order.
#[must_use]
pub fn pptx_cut_rels_root() -> Vec<u8> {
    cut_part_before_root(pptx_basic(), "ppt/_rels/presentation.xml.rels")
}

/// The deck `pptx_basic` states, with its first slide cut before its own end: the part states the
/// text up to the cut, and nothing after it.
#[must_use]
pub fn pptx_cut_slide() -> Vec<u8> {
    cut_part(pptx_basic(), "ppt/slides/slide1.xml")
}

/// The workbook `xlsx_basic` states, with every prefix renamed: a legal package a prefix-matching
/// reader would read as holding no sheets.
#[must_use]
pub fn xlsx_prefix_renamed() -> Vec<u8> {
    prefixes_renamed(xlsx_basic())
}

/// The workbook `xlsx_basic` states, with its first sheet cut before its own end: the part states
/// the cells up to the cut, and nothing after it.
#[must_use]
pub fn xlsx_cut_sheet() -> Vec<u8> {
    cut_part(xlsx_basic(), "xl/worksheets/sheet1.xml")
}

/// A workbook whose first sheet part is cut inside its root start tag, before `<worksheet>` opens:
/// the part states no cell at all, so nothing of it is delivered and the cut is named with the part.
#[must_use]
pub fn xlsx_cut_sheet_root() -> Vec<u8> {
    cut_part_before_root(xlsx_basic(), "xl/worksheets/sheet1.xml")
}

/// A workbook whose workbook part is cut inside its root start tag, before `<workbook>` opens: the
/// part names no sheet, so the file is declined whole.
#[must_use]
pub fn xlsx_cut_workbook_root() -> Vec<u8> {
    cut_part_before_root(xlsx_basic(), "xl/workbook.xml")
}

/// The conventional document with an element from a namespace the engine does not know beside its
/// body: content it does not recognise is carried, never a reason to refuse the page. The foreign
/// element reuses the local names of a paragraph and its text run, so a reader that matched the
/// local name alone would read it as the document's own prose.
#[must_use]
pub fn docx_foreign_namespace() -> Vec<u8> {
    docx_fill_body(&format!(
        r#"<x:p xmlns:x="urn:example:annotation"><x:t>not the engine's</x:t></x:p>{PREFIX_BODY}"#
    ))
}

/// A Word package whose body part declares no namespace at all: a name whose namespace the part
/// does not state is content the engine does not recognise, so the document reads as holding no
/// words rather than as an unreadable file.
#[must_use]
pub fn docx_no_namespace() -> Vec<u8> {
    let document =
        format!("{DECLARATION}<document><body><p><r><t>plain words</t></r></p></body></document>");
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word package whose body holds a proper paragraph beside a paragraph in no namespace and one
/// under a prefix the part never binds: unrecognised content does not corrupt the content the walk
/// does recognise.
#[must_use]
pub fn docx_no_namespace_paragraph() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"{PREFIX_WORD_NS}\"><w:body><w:p><w:r><w:t>kept</w:t></w:r></w:p><p><r><t>dropped</t></r></p><y:p><y:r><y:t>dropped</y:t></y:r></y:p></w:body></w:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A package whose body part is not well-formed XML: a paragraph closed while its run is open.
#[must_use]
pub fn docx_malformed_part() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"{PREFIX_WORD_NS}\"><w:body><w:p><w:r><w:t>Cut</w:t></w:p></w:r></w:body></w:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A package whose body part declares a namespace with a value the reader cannot unescape: an
/// entity reference XML does not define, which leaves the part's scope unknown, so no name below it
/// can be resolved and the part is named rather than read as one holding nothing.
#[must_use]
pub fn docx_undeclared_entity_in_declaration() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"{PREFIX_WORD_NS}\" xmlns:x=\"&undefined;\"><w:body><w:p><w:r><w:t>Unresolved</w:t></w:r></w:p></w:body></w:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A package whose body part holds one byte that is not valid UTF-8 between two readable words: the
/// reader consumes a text chunk before it decodes it, so the walk skips the chunk the byte is in and
/// goes on with what the part states around it. The byte stands in a `<w:t>` of its own, because a
/// text chunk runs to the next tag: one sharing an element with a word would cost that word too.
#[must_use]
pub fn docx_undecodable_run() -> Vec<u8> {
    let mut document = format!(
        "{DECLARATION}<w:document xmlns:w=\"{PREFIX_WORD_NS}\"><w:body><w:p><w:r><w:t xml:space=\"preserve\">Kept </w:t><w:t>"
    )
    .into_bytes();
    document.push(0xFF);
    document.extend_from_slice(
        b"</w:t><w:t xml:space=\"preserve\"> words</w:t></w:r></w:p></w:body></w:document>",
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A package whose body part is well-formed as far as it goes and then stops: the body and document
/// elements are never closed, so an edit refuses by naming the part rather than writing back a file
/// nothing can read.
#[must_use]
pub fn docx_body_unclosed() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"{PREFIX_WORD_NS}\"><w:body><w:p><w:r><w:t>Cut</w:t></w:r></w:p>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// The conventional document with its body cut inside its root start tag, before `<w:document>`
/// opens: the body states nothing, so it has no page.
#[must_use]
pub fn docx_cut_body_root() -> Vec<u8> {
    cut_part_before_root(docx_basic(), "word/document.xml")
}

/// A package whose body binds the conventional `w` prefix to a namespace the engine does not know:
/// the writing half cannot rewrite it to the conventional spelling without changing what its names
/// mean, so an edit refuses it with the part and the reason.
#[must_use]
pub fn docx_rebound_prefix() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"urn:other\"><w:body><w:p><w:r><w:t>Text</w:t></w:r></w:p></w:body></w:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// [`docx_rebound_prefix`] with a namespace whose value carries a line break and a terminal escape
/// followed by a colour sequence as raw bytes: the declaration's value is the document's bytes, and a
/// refusal that printed it unchanged would span lines and drive the terminal that showed it.
#[must_use]
pub fn docx_hostile_namespace() -> Vec<u8> {
    let document = format!(
        "{DECLARATION}<w:document xmlns:w=\"urn:other\n\u{1b}[31m\"><w:body><w:p><w:r><w:t>Text</w:t></w:r></w:p></w:body></w:document>"
    );
    docx_package_of(
        &document,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word package of one paragraph holding `text`: the sample a tag case differs in by one tag.
fn docx_fill_one_paragraph(text: &str) -> Vec<u8> {
    docx_fill_body(&fill_paragraph(text))
}

/// A Word part holding one paragraph: the header, footer, notes and comments parts a fill renders
/// are each one wrapper element around body paragraphs, and all of them open with the declaration.
fn word_part(open: &str, paragraph: &str, close: &str) -> String {
    format!("{DECLARATION}{open}{paragraph}{close}")
}

/// A Word package's `[Content_Types].xml` whose body part carries `main`: the document type
/// [`docx_content_types`] states, or the macro-enabled and template types a fill must recognise.
fn docx_content_types_of(
    main: &str,
    defaults: &[(&str, &str)],
    overrides: &[(&str, &str)],
) -> String {
    let mut types = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    ));
    for (extension, content_type) in defaults {
        types.push_str(&format!(
            r#"<Default Extension="{extension}" ContentType="{content_type}"/>"#
        ));
    }
    types.push_str(&format!(
        r#"<Override PartName="/word/document.xml" ContentType="{main}"/>"#
    ));
    for (part, content_type) in overrides {
        types.push_str(&format!(
            r#"<Override PartName="{part}" ContentType="{content_type}"/>"#
        ));
    }
    types.push_str("</Types>");
    types
}

/// A Word sample with a placeholder in every part family a fill reaches and in three it does not:
/// the settings, core, application, custom-properties and both diagram parts, the header, body,
/// footer, footnotes and comments, and a `customXml` item in the cover-page namespace — then an
/// endnote, a `customXml` item in a namespace of its own, a field instruction and a deleted
/// tracked-change run, which a fill leaves as they are. The body's own `{x}` is the one value both
/// a `w:t` and a `w:delText` spell, so a case shows which of the two was substituted.
#[must_use]
pub fn docx_fill_parts() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Body {main}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:instrText xml:space="preserve"> MERGEFIELD {x} </w:instrText></w:r>"#,
        r#"<w:r><w:t xml:space="preserve">{x}</w:t></w:r></w:p>"#,
        r#"<w:p><w:del w:id="1" w:author="Anna Petrova">"#,
        r#"<w:r><w:delText xml:space="preserve">{x}</w:delText></w:r></w:del></w:p>"#,
    );
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("Header {hdr}"),
        "</w:hdr>",
    );
    let footer = word_part(
        &format!(r#"<w:ftr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("Footer {ftr}"),
        "</w:ftr>",
    );
    let footnotes = word_part(
        &format!(r#"<w:footnotes {DOCX_NAMESPACES}><w:footnote w:id="1">"#),
        &fill_paragraph("Footnote {ftn}"),
        "</w:footnote></w:footnotes>",
    );
    let endnotes = word_part(
        &format!(r#"<w:endnotes {DOCX_NAMESPACES}><w:endnote w:id="1">"#),
        &fill_paragraph("Endnote {e}"),
        "</w:endnote></w:endnotes>",
    );
    let comments = word_part(
        &format!(r#"<w:comments {DOCX_NAMESPACES}><w:comment w:id="1" w:author="Anna Petrova">"#),
        &fill_paragraph("Comment {cmt}"),
        "</w:comment></w:comments>",
    );
    // A settings part holds no text element of its own: a fill reads the WordprocessingML text
    // elements wherever the part family states them, so the placeholder is written in a `w:t`.
    let settings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:zoom w:percent="100"/><w:t xml:space="preserve">{s}</w:t></w:settings>"#,
    );
    let core = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
        r#"xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
        "<dc:title>{core}</dc:title></cp:coreProperties>",
    );
    let app = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#,
        "<Company>{app}</Company></Properties>",
    );
    let custom = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" "#,
        r#"xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">"#,
        r#"<property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="Dept">"#,
        "<vt:lpwstr>{custom}</vt:lpwstr></property></Properties>",
    );
    let diagram_data = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst>"#,
        r#"<dgm:pt modelId="0"><dgm:t><a:p><a:r><a:t>{diag}</a:t></a:r></a:p></dgm:t></dgm:pt>"#,
        "</dgm:ptLst></dgm:dataModel>",
    );
    let diagram_drawing = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:sp>"#,
        r#"<dsp:txBody><a:p><a:r><a:t>{draw}</a:t></a:r></a:p></dsp:txBody></dsp:sp>"#,
        "</dsp:spTree></dsp:drawing>",
    );
    // The cover-page namespace is the one a Word fill renders a `customXml` item in; an item in any
    // other namespace is carried through with its placeholder untouched.
    let cover_page = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<coverPageProps xmlns="http://schemas.microsoft.com/office/2006/coverPageProps">"#,
        "<Abstract>{cx}</Abstract></coverPageProps>",
    );
    let other_item = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<other xmlns="http://example.com/other"><v>{cx2}</v></other>"#,
    );
    let rels = docx_rels(&[
        ("rId3", "header", "header1.xml"),
        ("rId4", "footer", "footer1.xml"),
        ("rId5", "footnotes", "footnotes.xml"),
        ("rId6", "endnotes", "endnotes.xml"),
        ("rId7", "comments", "comments.xml"),
        ("rId8", "settings", "settings.xml"),
    ]);
    let content_types = docx_content_types(
        &[],
        &[
            ("/word/header1.xml", DOCX_HEADER_TYPE),
            ("/word/footer1.xml", DOCX_FOOTER_TYPE),
            ("/word/footnotes.xml", DOCX_FOOTNOTES_TYPE),
            ("/word/endnotes.xml", DOCX_ENDNOTES_TYPE),
            ("/word/comments.xml", DOCX_COMMENTS_TYPE),
            ("/word/settings.xml", DOCX_SETTINGS_TYPE),
            ("/docProps/core.xml", DOCX_CORE_TYPE),
            ("/docProps/app.xml", DOCX_APP_TYPE),
            ("/docProps/custom.xml", DOCX_CUSTOM_TYPE),
            ("/word/diagrams/data1.xml", DOCX_DIAGRAM_DATA_TYPE),
            ("/word/diagrams/drawing1.xml", DOCX_DIAGRAM_DRAWING_TYPE),
            ("/customXml/item1.xml", "application/xml"),
            ("/customXml/item2.xml", "application/xml"),
        ],
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &rels,
        &content_types,
        &[
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/endnotes.xml", endnotes.as_bytes()),
            ("word/comments.xml", comments.as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
            ("docProps/core.xml", core.as_bytes()),
            ("docProps/app.xml", app.as_bytes()),
            ("docProps/custom.xml", custom.as_bytes()),
            ("word/diagrams/data1.xml", diagram_data.as_bytes()),
            ("word/diagrams/drawing1.xml", diagram_drawing.as_bytes()),
            ("customXml/item1.xml", cover_page.as_bytes()),
            ("customXml/item2.xml", other_item.as_bytes()),
        ],
    )
}

/// A Word sample with one paragraph per tag kind: a plain placeholder, a truthy section, an
/// inverted section over a falsy value, a raw tag holding a whole paragraph, a dash section, a
/// placeholder split across two runs, and a value with a line break in a bold run — the run's
/// properties are the ones the paragraph's second line is written with.
#[must_use]
pub fn docx_fill_tags() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Plain {name}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#sec}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Section body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/sec}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{^inv}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Inverted body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/inv}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{@raw}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{-w:p dash}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Dash body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/dash}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{na</w:t></w:r>"#,
        r#"<w:r><w:t xml:space="preserve">me}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">{lb}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample of five sections: one whose name no value answers for and whose body still
/// renders once, an inverted section whose name no value answers for and which is skipped, a
/// present-falsy section which is skipped, a present-falsy inverted section which renders, and a
/// section opened in one cell of a table row and closed in the other, so the row is its body.
#[must_use]
pub fn docx_fill_sections() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#gone}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Absent body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/gone}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{^noinv}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Inverted absent body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/noinv}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#off}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Falsy body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/off}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{^flip}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Inverted falsy body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/flip}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{^on}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Inverted truthy body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/on}</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="4675"/><w:gridCol w:w="4675"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#row}</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/row}</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Kept cell</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Kept cell two</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose section lives in the paragraph the section opens in and declares the
/// next-page break: one rendered copy of the section still inserts that section before itself and a
/// page break at its end, which is the only shape in which the next-page insert is
/// reachable with a scalar value.
#[must_use]
pub fn docx_fill_next_page() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">{#page}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Next page body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/page}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose closing tag sits in a paragraph whose end tag is spelled with the space XML
/// allows before the bracket: the pair is found exactly as it is for `</w:p>`, so each item renders
/// its own paragraph.
#[must_use]
pub fn docx_fill_spaced_paragraph_close() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Item {.}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/items}</w:t></w:r></w:p >"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose next-page section starts a paragraph loop, the item paragraph — the one each
/// copy is made of — spelling its end tag with the space XML allows before the bracket: each copy
/// still gets the page break the fill adds, inside that paragraph rather than in one of the break's
/// own.
#[must_use]
pub fn docx_fill_spaced_page_break() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">{#items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Item {.}</w:t></w:r></w:p >"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/items}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose five tags no value answers for: a plain placeholder, an empty brace pair,
/// a section, an inverted section, and a name that is a member of `Object.prototype` — the one
/// shape a lookup that is not own-property would render a function into.
#[must_use]
pub fn docx_fill_missing_shapes() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Plain {plain} here</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Braces {}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#gone}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Gone body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/gone}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{^noinv}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Noinv body</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/noinv}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Proto {toString}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample holding no placeholder at all: the body of a fill that declares nothing, which
/// the fill must carry through exactly — the text element keeps the shape it was written in.
#[must_use]
pub fn docx_fill_plain() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("Plain words and no placeholder"))
}

/// A Word sample whose one tag is `{.}` at the root, which names the request's whole `values` map.
#[must_use]
pub fn docx_fill_dot() -> Vec<u8> {
    docx_fill_one_paragraph("{.}")
}

/// A Word sample whose two tables are the shapes a fill repairs: a cell holding no paragraph,
/// which gets one, and a table holding no row, which is dropped; the body then ends with a table,
/// which gets the empty paragraph a document must end with. `tc`, `tr` and `tbl` spell the end tag
/// of a cell, a row and a table.
fn docx_fill_tables_with(tc: &str, tr: &str, tbl: &str) -> Vec<u8> {
    let body = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4675"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>{0}{1}{2}"#,
            r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="4675"/></w:tblGrid>{2}"#,
        ),
        tc, tr, tbl,
    );
    docx_fill_body(&body)
}

/// [`docx_fill_tables_with`] as OOXML ordinarily spells its tags.
#[must_use]
pub fn docx_fill_tables() -> Vec<u8> {
    docx_fill_tables_with("</w:tc>", "</w:tr>", "</w:tbl>")
}

/// [`docx_fill_tables_with`] with the cell's, row's and table's end tags spaced as XML allows: the
/// same two shapes are repaired.
#[must_use]
pub fn docx_fill_spaced_empty_table() -> Vec<u8> {
    docx_fill_tables_with("</w:tc >", "</w:tr >", "</w:tbl >")
}

/// A Word sample whose header and footer each end with a well-formed table followed by the
/// wrapper's own close tag, both spelled with the space XML allows before the bracket: the repair
/// that puts an empty paragraph after a table must not fire before a header's or footer's close.
#[must_use]
pub fn docx_fill_spaced_repair_closes() -> Vec<u8> {
    let table = concat!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="4675"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Cell {name}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
    );
    let header = format!("{DECLARATION}<w:hdr {DOCX_NAMESPACES}>{table}</w:hdr >");
    let footer = format!("{DECLARATION}<w:ftr {DOCX_NAMESPACES}>{table}</w:ftr >");
    docx_package_around(
        &fill_paragraph("Body"),
        DOCX_NAMESPACES,
        &docx_rels(&[
            ("rId7", "header", "header1.xml"),
            ("rId8", "footer", "footer1.xml"),
        ]),
        &docx_content_types(
            &[],
            &[
                ("/word/header1.xml", DOCX_HEADER_TYPE),
                ("/word/footer1.xml", DOCX_FOOTER_TYPE),
            ],
        ),
        &[
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
        ],
    )
}

/// A Word sample with two sections, each holding an empty text element: the first closes with the
/// space XML allows before the bracket, the second as OOXML ordinarily spells it. Both stay empty,
/// as the space-preserve pass reads each tag as the element's end.
#[must_use]
pub fn docx_fill_spaced_text_close() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#spaced}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t></w:t ></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/spaced}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#plain}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t></w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/plain}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose sections nest: an order repeats, and inside it the order's lines repeat,
/// with a name the items do not state read from the root the sections sit in.
#[must_use]
pub fn docx_fill_nested() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#orders}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Order {id} for {company}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#lines}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{sku} x {qty}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/lines}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/orders}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample with a section over a list and the template's own marker for the empty case: the
/// inverted section beside it.
#[must_use]
pub fn docx_fill_list() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Item {.}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{^items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">No items</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/items}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose table row is the section's body: the opening tag in the first cell and the
/// closing one in the last, with a header row before it and a row after it that the fill keeps. The
/// body states a page and a text size, so a filled report is laid out as a printed page — the
/// page-layout comparison sees the repeated rows as pages rather than each side's own defaults.
#[must_use]
pub fn docx_fill_rows() -> Vec<u8> {
    let body = concat!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/>"#,
        r#"<w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/>"#,
        r#"<w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar>"#,
        r#"</w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="3116"/><w:gridCol w:w="3116"/><w:gridCol w:w="3117"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="3116" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Name</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3116" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Role</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3117" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">City</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="3116" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#people}{name}</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3116" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{role}</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3117" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{city}{/people}</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="3116" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Total</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3116" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{total}</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3117" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">—</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
        r#"<w:p/>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="720" w:footer="720" w:gutter="0"/>"#,
        r#"</w:sectPr>"#,
    );
    let styles = format!(
        concat!(
            "{DECLARATION}<w:styles {DOCX_NAMESPACES}><w:docDefaults><w:rPrDefault><w:rPr>",
            r#"<w:sz w:val="22"/><w:szCs w:val="22"/>"#,
            "</w:rPr></w:rPrDefault></w:docDefaults></w:styles>",
        ),
        DECLARATION = DECLARATION,
        DOCX_NAMESPACES = DOCX_NAMESPACES,
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId1", "styles", "styles.xml")]),
        &docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]),
        &[("word/styles.xml", styles.as_bytes())],
    )
}

/// A Word sample whose section is a paragraph loop carrying a section break of its own: the body's
/// own properties state one header reference, and the section after the loop is continuous, which
/// is what makes the copies after the first declare themselves continuous. The header reference
/// names a header the package really holds, so the produced document opens. `reference` spells the
/// break's header reference and `close` the end tag of its section properties.
fn docx_fill_repeated_section_with(reference: &str, close: &str) -> Vec<u8> {
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">{{#items}}</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:sectPr>"#,
            "{}",
            "{}",
            r#"</w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">Item {{.}}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">{{/items}}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">After the loop</w:t></w:r></w:p>"#,
            // The document's own last section, where OOXML states it: continuous, so the copies the
            // fill makes declare themselves so too, and drawing the header the copies drop.
            r#"<w:sectPr><w:type w:val="continuous"/>"#,
            r#"<w:headerReference w:type="default" r:id="rId7"/></w:sectPr>"#,
        ),
        reference, close,
    );
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("Repeated section header"),
        "</w:hdr>",
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId7", "header", "header1.xml")]),
        &docx_content_types(&[], &[("/word/header1.xml", DOCX_HEADER_TYPE)]),
        &[("word/header1.xml", header.as_bytes())],
    )
}

/// [`docx_fill_repeated_section_with`] as OOXML ordinarily spells its tags.
#[must_use]
pub fn docx_fill_repeated_section() -> Vec<u8> {
    docx_fill_repeated_section_with(
        r#"<w:headerReference w:type="default" r:id="rId7"/>"#,
        "</w:sectPr>",
    )
}

/// [`docx_fill_repeated_section_with`] with the end tag spaced as XML allows, `</w:sectPr >`: a copy
/// still declares itself continuous, so it does not start a page of its own.
#[must_use]
pub fn docx_fill_spaced_section_close() -> Vec<u8> {
    docx_fill_repeated_section_with(
        r#"<w:headerReference w:type="default" r:id="rId7"/>"#,
        "</w:sectPr >",
    )
}

/// [`docx_fill_repeated_section_with`] with the header reference's attributes on the line below its
/// name, as XML allows: a copy still drops the header reference, so only the first copy and the
/// trailing section state one.
#[must_use]
pub fn docx_fill_wrapped_header_ref() -> Vec<u8> {
    docx_fill_repeated_section_with(
        "<w:headerReference\n w:type=\"default\" r:id=\"rId7\"/>",
        "</w:sectPr>",
    )
}

/// A Word sample whose paragraph loop states two section breaks of its own, neither declaring a
/// type, before the document's own continuous section: the section that follows the pair is the one
/// past both breaks. A fill that read the break after the body's first as the following section
/// would find it untyped and leave the copies to start pages of their own.
#[must_use]
pub fn docx_fill_two_body_sections() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Item {.}</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/items}</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:type w:val="continuous"/><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#,
    );
    docx_fill_body(body)
}

/// Three paragraphs around one `{#page}` section rendering `text` once: the shape a Word part
/// states so the section spans whole paragraphs.
fn fill_section_loop(text: &str) -> String {
    format!(
        concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">{{#page}}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">{{/page}}</w:t></w:r></w:p>"#,
        ),
        text = text,
    )
}

/// A Word sample whose body states a next-page section and whose header, footer, footnotes and
/// comments each state a section of their own with no break. The body's break sits at the index each
/// part's section pair spans, so a fill that walked every part against the body's list would insert
/// the body's break into each part.
#[must_use]
pub fn docx_fill_section_outside_body() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/>"#,
        r#"<w:headerReference w:type="default" r:id="rId3"/>"#,
        r#"<w:footerReference w:type="default" r:id="rId4"/>"#,
        r#"<w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Body</w:t></w:r></w:p>"#,
    );
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_section_loop("Header"),
        "</w:hdr>",
    );
    let footer = word_part(
        &format!(r#"<w:ftr {DOCX_NAMESPACES}>"#),
        &fill_section_loop("Footer"),
        "</w:ftr>",
    );
    let footnotes = word_part(
        &format!(r#"<w:footnotes {DOCX_NAMESPACES}><w:footnote w:id="1">"#),
        &fill_section_loop("Footnote"),
        "</w:footnote></w:footnotes>",
    );
    let comments = word_part(
        &format!(r#"<w:comments {DOCX_NAMESPACES}><w:comment w:id="1" w:author="Anna Petrova">"#),
        &fill_section_loop("Comment"),
        "</w:comment></w:comments>",
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[
            ("rId3", "header", "header1.xml"),
            ("rId4", "footer", "footer1.xml"),
            ("rId5", "footnotes", "footnotes.xml"),
            ("rId7", "comments", "comments.xml"),
        ]),
        &docx_content_types(
            &[],
            &[
                ("/word/header1.xml", DOCX_HEADER_TYPE),
                ("/word/footer1.xml", DOCX_FOOTER_TYPE),
                ("/word/footnotes.xml", DOCX_FOOTNOTES_TYPE),
                ("/word/comments.xml", DOCX_COMMENTS_TYPE),
            ],
        ),
        &[
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/comments.xml", comments.as_bytes()),
        ],
    )
}

/// A Word sample whose body, header and footer each state a next-page section of their own, each
/// with a property the others do not state: a fill reading each part's own breaks keeps them apart.
#[must_use]
pub fn docx_fill_own_sections() -> Vec<u8> {
    let loop_with_break = |properties: &str, text: &str| {
        format!(
            concat!(
                r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/>"#,
                "{properties}",
                r#"</w:sectPr></w:pPr><w:r><w:t xml:space="preserve">{{#page}}</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t xml:space="preserve">{{/page}}</w:t></w:r></w:p>"#,
            ),
            properties = properties,
            text = text,
        )
    };
    let body = loop_with_break(
        concat!(
            r#"<w:headerReference w:type="default" r:id="rId3"/>"#,
            r#"<w:footerReference w:type="default" r:id="rId4"/>"#,
            r#"<w:pgSz w:w="12240" w:h="15840"/><w:cols w:space="720"/>"#,
        ),
        "Body",
    );
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &loop_with_break(
            r#"<w:pgSz w:w="11906" w:h="16838"/><w:docGrid w:linePitch="360"/>"#,
            "Header",
        ),
        "</w:hdr>",
    );
    let footer = word_part(
        &format!(r#"<w:ftr {DOCX_NAMESPACES}>"#),
        &loop_with_break(
            r#"<w:pgSz w:w="8391" w:h="11906"/><w:pgMar w:top="1440" w:bottom="1440"/>"#,
            "Footer",
        ),
        "</w:ftr>",
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[
            ("rId3", "header", "header1.xml"),
            ("rId4", "footer", "footer1.xml"),
        ]),
        &docx_content_types(
            &[],
            &[
                ("/word/header1.xml", DOCX_HEADER_TYPE),
                ("/word/footer1.xml", DOCX_FOOTER_TYPE),
            ],
        ),
        &[
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
        ],
    )
}

/// A Word sample whose paragraph loop states two header references, one in each of two section
/// breaks: docxtemplater drops a copy's references only when the body states exactly one, so every
/// copy keeps both. Each names a header the package really holds, so the produced document opens.
#[must_use]
pub fn docx_fill_two_header_refs() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{#items}</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId7"/></w:sectPr></w:pPr>"#,
        r#"<w:r><w:t xml:space="preserve">Item {.}</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId8"/></w:sectPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/items}</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId7"/></w:sectPr>"#,
    );
    let first = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("First header"),
        "</w:hdr>",
    );
    let second = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("Second header"),
        "</w:hdr>",
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[
            ("rId7", "header", "header1.xml"),
            ("rId8", "header", "header2.xml"),
        ]),
        &docx_content_types(
            &[],
            &[
                ("/word/header1.xml", DOCX_HEADER_TYPE),
                ("/word/header2.xml", DOCX_HEADER_TYPE),
            ],
        ),
        &[
            ("word/header1.xml", first.as_bytes()),
            ("word/header2.xml", second.as_bytes()),
        ],
    )
}

/// A Word sample whose paragraph loop states one header reference, its break stating `sect_pr`
/// between the section properties' tags, and whose package holds the header the loop names; a
/// trailing section states the same reference, so the produced document opens.
fn docx_fill_one_header_ref(sect_pr: &str, header_text: &str) -> Vec<u8> {
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t xml:space="preserve">{{#items}}</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:sectPr>{}</w:sectPr></w:pPr>"#,
            r#"<w:r><w:t xml:space="preserve">Item {{.}}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">{{/items}}</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId7"/></w:sectPr>"#,
        ),
        sect_pr,
    );
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph(header_text),
        "</w:hdr>",
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId7", "header", "header1.xml")]),
        &docx_content_types(&[], &[("/word/header1.xml", DOCX_HEADER_TYPE)]),
        &[("word/header1.xml", header.as_bytes())],
    )
}

/// A Word sample whose repeated section states its header reference as a pair rather than as one
/// self-closing tag, its close tag spelled with the space XML allows before `>`: a copy after the
/// first drops the element with its close tag, so the document the fill produces is still
/// well-formed.
#[must_use]
pub fn docx_fill_paired_header_ref() -> Vec<u8> {
    docx_fill_one_header_ref(
        r#"<w:headerReference w:type="default" r:id="rId7"></w:headerReference >"#,
        "Paired reference header",
    )
}

/// A Word sample whose repeated section states a header reference it never closes, followed by the
/// page size and margins the section states: a copy after the first drops the header reference and
/// nothing else, so the page setup the sample carries is carried through even though the header
/// reference is malformed.
#[must_use]
pub fn docx_fill_unclosed_header_ref() -> Vec<u8> {
    docx_fill_one_header_ref(
        concat!(
            r#"<w:headerReference w:type="default" r:id="rId7">"#,
            r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418"/>"#,
        ),
        "Unclosed reference header",
    )
}

/// A document that states one name in its body and again in its header, neither of them filled: the
/// root scope is one copy of the whole fill, so the two are one gap.
#[must_use]
pub fn docx_fill_root_twice() -> Vec<u8> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{name}</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId7"/></w:sectPr>"#,
    );
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("{name}"),
        "</w:hdr>",
    );
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId7", "header", "header1.xml")]),
        &docx_content_types(&[], &[("/word/header1.xml", DOCX_HEADER_TYPE)]),
        &[("word/header1.xml", header.as_bytes())],
    )
}

/// The `h` a presentation table row states in these samples by default, in EMU — the row height a
/// frame computed for a table of such rows is per row. A sample that needs other heights states them
/// itself, as [`pptx_fill_overgrown_rows_table`] does.
pub const PPTX_ROW_HEIGHT: u32 = 370840;

/// One cell of a presentation table holding `text`.
fn pptx_table_cell(text: &str) -> String {
    format!("<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{text}</a:t></a:r></a:p>")
}

/// One row of a presentation table, from the markup each of its cells holds: a paragraph, or a table
/// a cell draws. `height` is the `h` the row states, in EMU.
fn pptx_table_row_of(cells: &[String], row_id: u32, height: u64) -> String {
    let mut row = format!(r#"<a:tr h="{height}">"#);
    for cell in cells {
        row.push_str("<a:tc><a:txBody><a:bodyPr/>");
        row.push_str(cell);
        row.push_str("</a:txBody></a:tc>");
    }
    row.push_str(
        "<a:extLst><a:ext uri=\"{0D108BD9-81ED-4DB2-BD59-A6C34878D82A}\">\
         <a16:rowId xmlns:a16=\"http://schemas.microsoft.com/office/drawing/2014/main\" val=\"",
    );
    row.push_str(&row_id.to_string());
    row.push_str("\"/></a:ext></a:extLst></a:tr>");
    row
}

/// One row of a presentation table: its three cells and the `a16:rowId` PowerPoint writes on it.
fn pptx_table_row(cells: [&str; 3], row_id: u32) -> String {
    pptx_table_row_of(&cells.map(pptx_table_cell), row_id, PPTX_ROW_HEIGHT.into())
}

/// A slide drawing a three-column table of `rows`, whose frame states `PPTX_ROW_HEIGHT` for each of
/// them: the extent the fill grows. A sample whose rows state another height, or whose cell holds a
/// table, states a frame the rows it draws do not fill.
fn pptx_table_slide(rows: &[String]) -> Vec<u8> {
    let height = PPTX_ROW_HEIGHT * u32::try_from(rows.len()).expect("a table of rows");
    // The frame's extent, followed by an extension element PowerPoint writes beside it: the fill
    // grows the extent, not the extension.
    let frame = format!(
        concat!(
            r#"<p:xfrm><a:off x="0" y="0"/><a:ext cx="6000000" cy="{}"/>"#,
            r#"<a:extLst><a:ext uri="{{11111111-1111-1111-1111-111111111111}}"/></a:extLst></p:xfrm>"#,
        ),
        height,
    );
    pptx_table_slide_in(
        &pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Table"),
        &frame,
        rows,
    )
}

/// A slide drawing the shapes `prefix` states and then a three-column table of `rows`, in a graphic
/// frame that states `frame`.
fn pptx_table_slide_in(prefix: &str, frame: &str, rows: &[String]) -> Vec<u8> {
    let table = format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="10" name="Table"/>"#,
            r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
            "{}",
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">"#,
            r#"<a:tbl><a:tblGrid><a:gridCol w="2000000"/><a:gridCol w="2000000"/><a:gridCol w="2000000"/></a:tblGrid>"#,
            "{}",
            "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        ),
        frame,
        rows.join(""),
    );
    let slide = pptx_slide(&format!("{prefix}{table}"));
    pptx_package(&[slide], None)
}

/// A deck whose one slide draws a table with a header row, a row the fill repeats — its opening tag
/// in the first cell and its closing tag in the last — and a row after it the fill keeps.
#[must_use]
pub fn pptx_fill_table() -> Vec<u8> {
    pptx_table_slide(&[
        pptx_table_row(["Name", "Role", "City"], 1000),
        pptx_table_row(["{#rows}{name}", "{role}", "{city}{/rows}"], 2000),
        pptx_table_row(["Total", "{total}", "—"], 3000),
    ])
}

/// A deck like [`pptx_fill_table`] whose repeated body spans two rows: the section opens in the
/// first row and closes in the second, so every item renders a row of two. The two rows' ids are a
/// gap apart — a multiple of the body's row count — which is the shape a step of the row count would
/// let collide across copies.
#[must_use]
pub fn pptx_fill_two_row_table() -> Vec<u8> {
    pptx_table_slide(&[
        pptx_table_row(["Name", "Role", "City"], 1000),
        pptx_table_row(["{#rows}{name}", "{role}", "{city}"], 2000),
        pptx_table_row(["{note}", "—", "{/rows}"], 2004),
        pptx_table_row(["Total", "{total}", "—"], 3000),
    ])
}

/// A deck whose repeated row holds a table of its own: the row an outer section repeats carries a
/// nested table whose rows a section repeats once per item, so every copy of the outer row draws rows
/// of both numberings. The frame states the outer table's three rows and grows by the outer row each
/// extra copy adds; the rows a cell's table draws add none to the table around it, so the frame stays
/// short of the twelve rows a two-by-two fill draws.
#[must_use]
pub fn pptx_fill_nested_rows_table() -> Vec<u8> {
    pptx_fill_deck_with_nested_table(&[(4000, "{#notes}{note}"), (4001, "{label}{/notes}")])
}

/// A deck whose repeated row holds a table of its own that no section repeats: the outer row's cell
/// draws two rows, which add none to the table around it, so the frame grows by the outer row alone
/// and the rows the cell draws are numbered with the copy's own.
#[must_use]
pub fn pptx_fill_static_nested_table() -> Vec<u8> {
    pptx_fill_deck_with_nested_table(&[(4000, "A"), (4001, "B")])
}

/// A deck whose repeated row's first cell draws a table of one row per `(id, text)` in `rows`.
fn pptx_fill_deck_with_nested_table(rows: &[(u32, &str)]) -> Vec<u8> {
    let height = PPTX_ROW_HEIGHT.into();
    let inner = rows
        .iter()
        .map(|(id, text)| pptx_table_row_of(&[pptx_table_cell(text)], *id, height))
        .collect::<String>();
    let inner = format!(
        "{}{inner}</a:tbl>",
        r#"<a:tbl><a:tblGrid><a:gridCol w="1000000"/></a:tblGrid>"#,
    );
    let outer = format!("{}{}", pptx_table_cell("{#rows}{name}"), inner);
    pptx_table_slide(&[
        pptx_table_row(["Name", "Role", "City"], 1000),
        pptx_table_row_of(
            &[
                outer,
                pptx_table_cell("{role}"),
                pptx_table_cell("{city}{/rows}"),
            ],
            2000,
            height,
        ),
        pptx_table_row(["Total", "{total}", "—"], 3000),
    ])
}

/// A deck whose repeated table's graphic frame states no `p:xfrm` at all, after a chart whose frame
/// states one: the fill has no extent of the table's to grow, so the chart's stays as it is rather
/// than being grown in the table's place.
#[must_use]
pub fn pptx_fill_frameless_table() -> Vec<u8> {
    let chart = concat!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="Chart"/>"#,
        r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
        r#"<p:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="700000"/></p:xfrm>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"/>"#,
        r#"</a:graphic></p:graphicFrame>"#,
    );
    pptx_table_slide_in(
        chart,
        "",
        &[
            pptx_table_row(["Name", "Role", "City"], 1000),
            pptx_table_row(["{#rows}{name}", "{role}", "{city}{/rows}"], 2000),
            pptx_table_row(["Total", "{total}", "—"], 3000),
        ],
    )
}

/// A deck whose repeated body is two rows stating the largest height a row can state: a plain sum of
/// them overflows, which a debug build answers as an engine failure for a document's own numbers,
/// while the frame's growth saturates.
#[must_use]
pub fn pptx_fill_overgrown_rows_table() -> Vec<u8> {
    const TALL: u64 = i64::MAX as u64;
    pptx_table_slide(&[
        pptx_table_row(["Name", "Role", "City"], 1000),
        pptx_table_row_of(
            &[
                pptx_table_cell("{#rows}{name}"),
                pptx_table_cell("{role}"),
                pptx_table_cell("{city}"),
            ],
            2000,
            TALL,
        ),
        pptx_table_row_of(
            &[
                pptx_table_cell("{note}"),
                pptx_table_cell("—"),
                pptx_table_cell("{/rows}"),
            ],
            2001,
            TALL,
        ),
        pptx_table_row(["Total", "{total}", "—"], 3000),
    ])
}

/// A macro-enabled Word sample: the body's own part is declared as the macro-enabled main type,
/// which a fill reads as the body it renders just as it reads the document type.
#[must_use]
pub fn docx_fill_macro() -> Vec<u8> {
    docx_package_around(
        &fill_paragraph("Macro body {name}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types_of(DOCX_MACRO_MAIN_TYPE, &[], &[]),
        &[],
    )
}

/// A Word sample whose body part is declared as a template's main type while the file is named a
/// document: the family is the one the part declares, not the one the name spells.
#[must_use]
pub fn docx_fill_template_style() -> Vec<u8> {
    docx_package_around(
        &fill_paragraph("Template body {name}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types_of(DOCX_TEMPLATE_MAIN_TYPE, &[], &[]),
        &[],
    )
}

/// A Word sample carrying a signature part: a fill renders the body and carries the signature
/// through, saying nothing about it — the note an edit prints is the edit's own.
#[must_use]
pub fn docx_fill_signed() -> Vec<u8> {
    let signature = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"/>"#,
    );
    docx_package_around(
        &fill_paragraph("Signed body {name}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[("_xmlsignatures/sig1.xml", signature.as_bytes())],
    )
}

/// A Word sample whose `[Content_Types].xml` declares the document main type on a part the package
/// does not hold, while the real body is declared only by the `xml` default: a fill finds no main
/// part, so nothing is rendered and the body is carried through with its placeholder.
#[must_use]
pub fn docx_fill_without_main_type() -> Vec<u8> {
    let content_types = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/word/document2.xml" ContentType="{}"/>"#,
            r#"</Types>"#,
        ),
        DOCX_MAIN_TYPE,
    );
    docx_package_around(
        &fill_paragraph("Body {b}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &content_types,
        &[],
    )
}

/// A Word sample whose `[Content_Types].xml` declares a header part and no main type at all: the
/// header is the one part a fill renders, and the body is carried through with its placeholder.
#[must_use]
pub fn docx_fill_header_only() -> Vec<u8> {
    let header = word_part(
        &format!(r#"<w:hdr {DOCX_NAMESPACES}>"#),
        &fill_paragraph("Header {h}"),
        "</w:hdr>",
    );
    let content_types = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/word/header1.xml" ContentType="{}"/>"#,
            r#"</Types>"#,
        ),
        DOCX_HEADER_TYPE,
    );
    let rels = docx_rels(&[("rId3", "header", "header1.xml")]);
    docx_package_around(
        &fill_paragraph("Body {b}"),
        DOCX_NAMESPACES,
        &rels,
        &content_types,
        &[("word/header1.xml", header.as_bytes())],
    )
}

/// A file named as a Word document whose bytes are not a ZIP at all: the package a fill cannot even
/// open, which it refuses by name.
#[must_use]
pub fn docx_fill_unreadable() -> Vec<u8> {
    b"this is not a zip archive, and says so in the first bytes".to_vec()
}

/// A ZIP archive holding one text part and no part of any document family: the sample whose family
/// nothing declares, which a fill refuses as unidentifiable.
#[must_use]
pub fn docx_fill_plain_archive() -> Vec<u8> {
    package(&[("hello.txt", b"hello there")])
}

/// A Word sample whose one paragraph holds a tag that is never closed.
#[must_use]
pub fn docx_fill_unclosed() -> Vec<u8> {
    docx_fill_one_paragraph("{name")
}

/// A Word sample whose one paragraph opens a tag twice.
#[must_use]
pub fn docx_fill_duplicate_open() -> Vec<u8> {
    docx_fill_one_paragraph("{{name}")
}

/// A Word sample whose one paragraph closes a tag twice.
#[must_use]
pub fn docx_fill_duplicate_close() -> Vec<u8> {
    docx_fill_one_paragraph("{name}}")
}

/// A Word sample whose one paragraph closes a tag nothing opened.
#[must_use]
pub fn docx_fill_unopened() -> Vec<u8> {
    docx_fill_one_paragraph("name}")
}

/// A Word sample whose section is opened and never closed.
#[must_use]
pub fn docx_fill_unclosed_loop() -> Vec<u8> {
    docx_fill_body(&format!(
        "{}{}",
        fill_paragraph("{#a}"),
        fill_paragraph("Loop body")
    ))
}

/// A Word sample whose section is closed and never opened.
#[must_use]
pub fn docx_fill_unopened_loop() -> Vec<u8> {
    docx_fill_one_paragraph("{/a}")
}

/// A Word sample whose section is opened under one name and closed under another.
#[must_use]
pub fn docx_fill_mismatch_close() -> Vec<u8> {
    docx_fill_body(&format!(
        "{}{}{}",
        fill_paragraph("{#a}"),
        fill_paragraph("Loop body"),
        fill_paragraph("{/b}")
    ))
}

/// A Word sample whose section is opened inside a table cell, beside text, and closed after the
/// table: the pair the fill cannot expand without breaking the row apart.
#[must_use]
pub fn docx_fill_loop_position() -> Vec<u8> {
    let body = concat!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="4675"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Start {#a} here</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{/a}</w:t></w:r></w:p>"#,
    );
    docx_fill_body(body)
}

/// A Word sample whose raw tag shares its paragraph with text.
#[must_use]
pub fn docx_fill_raw_with_text() -> Vec<u8> {
    docx_fill_one_paragraph("x {@raw}")
}

/// A Word sample whose raw tag is alone in its paragraph, for a case that answers it with a number.
#[must_use]
pub fn docx_fill_raw_value() -> Vec<u8> {
    docx_fill_one_paragraph("{@raw}")
}

/// A Word sample whose one placeholder a case answers with a value holding a character no XML
/// document may carry.
#[must_use]
pub fn docx_fill_corrupt() -> Vec<u8> {
    docx_fill_one_paragraph("{v}")
}

/// A Word sample whose one paragraph changes the delimiters halfway through: `{name}` is read with
/// the braces the sample opened with, `[name]` and `[x]` with the ones the tag switched to.
#[must_use]
pub fn docx_fill_delimiter() -> Vec<u8> {
    docx_fill_one_paragraph("Hi {name}, {=[ ]=}then [name] and [x]")
}

/// A Word sample whose one paragraph holds two tags a case answers with values the XML cannot carry:
/// the sample whose render-time errors are collected rather than stopped at the first.
#[must_use]
pub fn docx_fill_multi_error() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("one {a} two {b}"))
}

/// A Word sample whose one paragraph holds a delimiter tag that names no delimiters: the sample the
/// fill cannot parse at all.
#[must_use]
pub fn docx_fill_bad_delimiters() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{=[ ]}"))
}

/// A Word sample whose one paragraph is not well-formed XML, because a bare `<` opens no element:
/// the sample an XML parser rejects as invalid.
#[must_use]
pub fn docx_fill_invalid_xml() -> Vec<u8> {
    docx_fill_body("<w:p><w:r><w:t>a < b</w:t></w:r></w:p>")
}

/// A Word sample whose one paragraph nests a `w:t` inside a `w:t` and closes them the wrong way
/// round: the sample an XML parser rejects as malformed.
#[must_use]
pub fn docx_fill_malformed_xml() -> Vec<u8> {
    docx_fill_body("<w:p><w:r><w:t>a<w:t>b</w:t></w:t></w:r></w:p>")
}

/// A Word sample whose settings part holds a placeholder a case answers with a corrupt value while
/// its main part holds an unclosed section: docxtemplater compiles every part before it renders
/// any, so only the compile failure is reported and the settings value never renders.
#[must_use]
pub fn docx_fill_compile_before_render() -> Vec<u8> {
    let settings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:t xml:space="preserve">{a}</w:t></w:settings>"#,
    );
    docx_package_around(
        &fill_paragraph("{#a}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[("/word/settings.xml", DOCX_SETTINGS_TYPE)]),
        &[("word/settings.xml", settings.as_bytes())],
    )
}

/// A Word sample whose settings part fails to pair while its main part's change tag names no
/// delimiters: docxtemplater lexes every part before it postparses any, so the thrown sentence is
/// the one reported.
#[must_use]
pub fn docx_fill_thrown_before_postparse() -> Vec<u8> {
    let settings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:t xml:space="preserve">{#a}x{/b}</w:t></w:settings>"#,
    );
    docx_package_around(
        &fill_paragraph("{=[ ]}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[("/word/settings.xml", DOCX_SETTINGS_TYPE)]),
        &[("word/settings.xml", settings.as_bytes())],
    )
}

/// A Word sample whose body holds a raw tag in a run outside any paragraph: docxtemplater
/// refuses it with the raw module's own sentence rather than the generic missing-tag one.
#[must_use]
pub fn docx_fill_raw_outside_paragraph() -> Vec<u8> {
    docx_fill_body(r#"<w:r><w:t xml:space="preserve">{@x}</w:t></w:r>"#)
}

/// A Word sample whose one paragraph holds two raw tags: docxtemplater names the first of them
/// as the paragraph's only text and skips the limit inside it.
#[must_use]
pub fn docx_fill_raw_two_in_paragraph() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{@a}{@b}"))
}

/// A Word sample whose two raw tags sit outside any paragraph: each misuse is reported, joined.
#[must_use]
pub fn docx_fill_raw_two_outside() -> Vec<u8> {
    docx_fill_body(concat!(
        r#"<w:r><w:t xml:space="preserve">{@a}</w:t></w:r>"#,
        r#"<w:r><w:t xml:space="preserve">{@b}</w:t></w:r>"#,
    ))
}

/// A Word sample whose raw tag sits in a paragraph of its own and whose section names a close that
/// does not match it: a pairing failure and a raw failure in one part.
#[must_use]
pub fn docx_fill_raw_and_section() -> Vec<u8> {
    docx_fill_body(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">{@a} x</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">{#s}y{/t}</w:t></w:r></w:p>"#,
    ))
}

/// A Word sample whose section expands to a table row the sample does not hold: both edges are
/// named.
#[must_use]
pub fn docx_fill_tag_not_found() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{-w:tr a}x{/a}"))
}
/// A Word sample whose two top-level sections expand to rows that overlap: the first opens in the
/// first row and closes in the second, and the second opens in that same row.
#[must_use]
pub fn docx_fill_unbalanced_loops() -> Vec<u8> {
    docx_fill_body(concat!(
        r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t xml:space="preserve">{#a}</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t xml:space="preserve">{/a}</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:p><w:r><w:t xml:space="preserve">{#b}</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t xml:space="preserve">{/b}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
    ))
}

/// A Word sample whose change tag names delimiters one of which is a prefix of the other.
#[must_use]
pub fn docx_fill_prefix_delimiters() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{=[[ [[[=}[[[a[[x"))
}

/// A Word sample whose unterminated change is followed by a tag the new delimiters open and never
/// close.
#[must_use]
pub fn docx_fill_unterminated_unclosed() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{=@ #= @x"))
}

/// A Word sample whose unterminated change is followed by a tag the new delimiters close and never
/// open.
#[must_use]
pub fn docx_fill_unterminated_unopened() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{=@ #= name#"))
}

/// A Word sample declaring two main-type parts: every one of them is templated and filled.
#[must_use]
pub fn docx_fill_two_main_parts() -> Vec<u8> {
    let second = format!(
        "{DECLARATION}<w:document {DOCX_NAMESPACES}><w:body>{}</w:body></w:document>",
        fill_paragraph("{second}")
    );
    docx_package_around(
        &fill_paragraph("{first}"),
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[("/word/document2.xml", DOCX_MAIN_TYPE)]),
        &[("word/document2.xml", second.as_bytes())],
    )
}

/// A Word package with two main-type parts, each opening a section in the paragraph that carries
/// the loop tag. Their sections differ: the first is `continuous` and the second `nextPage`, so the
/// first part inserts nothing while the second inserts its own section and a page break.
#[must_use]
pub fn docx_fill_two_main_sections() -> Vec<u8> {
    let part = |kind: &str, text: &str| {
        let body = format!(
            concat!(
                r#"<w:p><w:pPr><w:sectPr><w:type w:val="{kind}"/>"#,
                r#"<w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:pPr>"#,
                r#"<w:r><w:t xml:space="preserve">{{#page}}</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t xml:space="preserve">{{/page}}</w:t></w:r></w:p>"#,
            ),
            kind = kind,
            text = text,
        );
        format!("{DECLARATION}<w:document {DOCX_NAMESPACES}><w:body>{body}</w:body></w:document>")
    };
    docx_package_of(
        part("continuous", "Body A"),
        &docx_rels(&[]),
        &docx_content_types(&[], &[("/word/document2.xml", DOCX_MAIN_TYPE)]),
        &[("word/document2.xml", part("nextPage", "Body B").as_bytes())],
    )
}

/// A Word sample whose paragraph holds an unterminated delimiter-change tag: docxtemplater records
/// the change pair with its closing end outside the text, and its per-part split stops at that
/// out-of-range match, so the sample is produced unchanged.
#[must_use]
pub fn docx_fill_unterminated_delimiter() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{=@ #="))
}

/// A Word sample whose unterminated delimiter change is followed by text written in the delimiters
/// it names: the split stopped before that text, so it is never parsed as a tag.
#[must_use]
pub fn docx_fill_unterminated_delimiter_then_tag() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{=@ #= @name#"))
}

/// A Word sample whose tag before an unterminated delimiter change is still filled, and whose text
/// between the tag and the change docxtemplater repeats in the tail.
#[must_use]
pub fn docx_fill_unterminated_after_tag() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{a} {=@ #= @b#"))
}

/// A Word sample addressing an array's or a string's own members: index 0, index 1 and `length`.
#[must_use]
pub fn docx_fill_scope() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("{0}{1}{length}"))
}

/// A ZIP archive holding no entry at all: a package whose content types identify no family.
#[must_use]
pub fn fill_empty_zip() -> Vec<u8> {
    zip::ZipWriter::new(Cursor::new(Vec::new()))
        .finish()
        .expect("a ZIP writer closes the archive it built")
        .into_inner()
}

/// A real presentation package under a `.docx` name: a fill asked for the Word family reads the
/// family from the package's parts, and a deck is refused rather than rendered.
#[must_use]
pub fn pptx_deck_named_docx() -> Vec<u8> {
    pptx_package(
        &[pptx_slide(&format!(
            "{}{}",
            pptx_text_shape(
                2,
                "Title",
                r#"<p:ph type="title"/>"#,
                "Deck named as a document"
            ),
            pptx_text_shape(
                3,
                "Body",
                r#"<p:ph type="body" idx="1"/>"#,
                "Deck body {name}"
            ),
        ))],
        None,
    )
}

/// A real Word package under a `.pptx` name: the same mismatch the other way round.
#[must_use]
pub fn docx_package_named_pptx() -> Vec<u8> {
    docx_fill_body(&fill_paragraph("Word body {name}"))
}

/// One DrawingML run holding `text`, the unit a slide paragraph is assembled from.
fn pptx_run(text: &str) -> String {
    format!(
        r#"<a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r>"#,
        escape(text)
    )
}

/// A slide shape whose text body holds `paragraphs`, each written as its own `a:p`: the shape a
/// case needs when one paragraph carries a tag of its own or a placeholder spans two runs.
fn pptx_paragraph_shape(id: u32, name: &str, placeholder: &str, paragraphs: &[String]) -> String {
    let body: String = paragraphs
        .iter()
        .map(|paragraph| format!("<a:p>{paragraph}</a:p>"))
        .collect();
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{}"/>"#,
            r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>{}</p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp>"#,
        ),
        id, name, placeholder, body,
    )
}

/// A deck whose one slide carries the tag kinds a presentation reads: a plain placeholder, a
/// truthy section, an inverted section over a falsy value, a placeholder split across two runs,
/// and a value with a line break. A presentation has no space-preserving module, so its text
/// elements are written bare.
#[must_use]
pub fn pptx_fill_tags() -> Vec<u8> {
    let paragraphs = vec![
        pptx_run("Plain {name}"),
        pptx_run("{#sec}"),
        pptx_run("Section body"),
        pptx_run("{/sec}"),
        pptx_run("{^inv}"),
        pptx_run("Inverted body"),
        pptx_run("{/inv}"),
        format!("{}{}", pptx_run("{na"), pptx_run("me}")),
        pptx_run("{lb}"),
    ];
    let slide = pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Tags"),
        pptx_paragraph_shape(3, "Body", r#"<p:ph type="body" idx="1"/>"#, &paragraphs),
    ));
    pptx_package(&[slide], None)
}

/// A deck whose first slide has speaker notes: the notes page carries a section tag, which the
/// fill reads as a plain name and leaves literal, and a `customXml` item carries a placeholder,
/// which a presentation does not render at all.
#[must_use]
pub fn pptx_fill_notes() -> Vec<u8> {
    let cover_page = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<coverPageProps xmlns="http://schemas.microsoft.com/office/2006/coverPageProps">"#,
        "<Abstract>{v}</Abstract></coverPageProps>",
    );
    let slide = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Notes"),
        pptx_text_shape(
            3,
            "Body",
            r#"<p:ph type="body" idx="1"/>"#,
            "Notes body {name}"
        ),
    )))
    .with_notes("{#sec} and {x} and {y}");
    pptx_deck(
        &[slide],
        "",
        "",
        &[("customXml/item1.xml", cover_page.as_bytes())],
    )
}

/// A macro-enabled deck: its presentation part is declared as the macro-enabled main type and the
/// package carries a macro project beside its slide.
#[must_use]
pub fn pptx_fill_macro() -> Vec<u8> {
    let slides = vec![pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Macro deck"),
        pptx_text_shape(
            3,
            "Body",
            r#"<p:ph type="body" idx="1"/>"#,
            "Macro body {name}"
        ),
    ))];
    let presentation = pptx_presentation_of(r#"<p:sldId id="256" r:id="rId3"/>"#, None, PPTX_SIZES);
    let presentation_rels = pptx_presentation_rels_of(&["slides/slide1.xml"], false);
    let types = pptx_deck_types(
        PPTX_MACRO_MAIN_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml"],
        true,
        false,
        &[("ppt/vbaProject.bin", PPTX_VBA_TYPE)],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    parts.push(("ppt/vbaProject.bin".to_owned(), b"macro project".to_vec()));
    pptx_package_of(Some(&types), parts)
}

/// A deck whose `[Content_Types].xml` declares a slide part and no presentation main type, while
/// the presentation part is present but declared only by the `xml` default: the slide is the one
/// part a fill renders.
#[must_use]
pub fn pptx_fill_slide_only() -> Vec<u8> {
    let slides = vec![pptx_slide(&format!(
        "{}{}",
        pptx_text_shape(2, "Title", r#"<p:ph type="title"/>"#, "Slide only"),
        pptx_text_shape(
            3,
            "Body",
            r#"<p:ph type="body" idx="1"/>"#,
            "Slide body {name}"
        ),
    ))];
    let presentation = pptx_presentation_of(r#"<p:sldId id="256" r:id="rId3"/>"#, None, PPTX_SIZES);
    let presentation_rels = pptx_presentation_rels_of(&["slides/slide1.xml"], false);
    let types = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/ppt/slides/slide1.xml" ContentType="{}"/>"#,
            r#"</Types>"#,
        ),
        PPTX_SLIDE_TYPE,
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

// ── xlsx: the fill_template samples ─────────────────────────────────────────────────────────
// A workbook fill is its own path: the cell pass over every `xl/worksheets/sheet<digits>.xml`
// part and then the shared-string table's own pass. The samples below state one thing each: what
// a cell's text may be held in, which parts the pass reaches, the order it reports names in, and
// the package shapes it fills or refuses.

/// The content type of a macro-enabled workbook's main part.
const XLSX_MACRO_MAIN_TYPE: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";
/// The content type of a workbook template's main part.
const XLSX_TEMPLATE_MAIN_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";
/// The declaration of a workbook's macro project part.
const XLSX_VBA_DEFAULT: &str =
    r#"<Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/>"#;
/// The declaration of a package's own signature part.
const XLSX_SIGNATURE_OVERRIDE: &str = concat!(
    r#"<Override PartName="/_xmlsignatures/sig1.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml"/>"#,
);

/// A package's signature part: a fill copies it through untouched.
const XLSX_SIGNATURE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo/></Signature>"#,
);

/// `content_types` with `declarations` inserted before its closing tag.
fn xlsx_declaring(content_types: &str, declarations: &str) -> String {
    content_types.replace("</Types>", &format!("{declarations}</Types>"))
}

/// One worksheet part whose `A1` holds `text` as an inline string: the cell shape a fill case's
/// placeholder is written in, so the difference a case shows is the value's, never the markup's.
fn xlsx_fill_a1(text: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{}</t></is></c></row></sheetData>"#,
            r#"</worksheet>"#,
        ),
        text,
    )
}

/// A one-sheet workbook named `People`: the worksheet part `part` holds `sheet` and is reached
/// through the relationship target `part` without its `xl/` prefix, the package declares
/// `content_types`, and `extra` parts sit beside them.
fn xlsx_fill_package(
    part: &str,
    sheet: &str,
    content_types: &str,
    extra: &[(&str, &[u8])],
) -> Vec<u8> {
    let target = part
        .strip_prefix("xl/")
        .expect("a worksheet part sits under xl/");
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="People" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", target)]);
    let mut parts: Vec<(&str, &[u8])> = vec![(part, sheet.as_bytes())];
    parts.extend_from_slice(extra);
    xlsx_package_around(workbook, &workbook_rels, content_types, &parts)
}

/// A workbook whose strings live in the shared table: a whole-cell shared string, a partial one,
/// an entry nothing references, a cell with no `r`, an inline number and boolean, a placeholder
/// written with doubled braces, a section tag and a formula-looking value — every shape the fill's
/// two passes tell apart, in one sheet.
#[must_use]
pub fn xlsx_fill_strings() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1">"#,
        r#"<c r="A1" t="inlineStr"><is><t>{inline}</t></is></c>"#,
        r#"<c r="B1" s="1" t="s"><v>0</v></c>"#,
        r#"<c r="C1" s="1" t="s"><v>1</v></c>"#,
        r#"<c r="D1" s="1" t="s"><v>2</v></c>"#,
        r#"<c r="E1" t="s"><v>6</v></c>"#,
        r#"<c r="F1" t="s"><v>7</v></c>"#,
        r#"</row>"#,
        r#"<row r="2">"#,
        r#"<c r="A2" t="s"><v>3</v></c>"#,
        r#"<c r="B2" t="inlineStr"><is><t>{numInline}</t></is></c>"#,
        r#"<c r="C2" t="inlineStr"><is><t>{{dbl}}</t></is></c>"#,
        r#"<c r="D2" t="inlineStr"><is><t>{#sec}x{/sec}</t></is></c>"#,
        r#"</row>"#,
        r#"<row r="3">"#,
        r#"<c t="inlineStr"><is><t>{noAddr}</t></is></c>"#,
        r#"<c r="B3" t="inlineStr"><is><t>{formula}</t></is></c>"#,
        r#"<c r="C3" t="inlineStr"><is><t>{boolInline}</t></is></c>"#,
        r#"</row>"#,
        r#"<row r="4">"#,
        r#"<c r="A4" s="1" cm="1" t="inlineStr"><is><r><rPr><b/></rPr><t>{runs}</t></r><r><t> tail</t></r></is></c>"#,
        r#"</row>"#,
        r#"</sheetData></worksheet>"#,
    );
    // `count` and `uniqueCount` are deliberately 99: a fill that recomputed them would diverge.
    let shared = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="99" uniqueCount="99">"#,
        r#"<si><t>{wholeText}</t></si>"#,
        r#"<si><t>{wholeBool}</t></si>"#,
        r#"<si><t>{wholeNum}</t></si>"#,
        r#"<si><r><t>partial </t></r><r><t>{partialName}</t></r></si>"#,
        r#"<si><t>{unreferenced}</t></si>"#,
        r#"<si><t>plain</t></si>"#,
        r#"<si><r><t>missing </t></r><r><t>{absentPartial}</t></r></si>"#,
        r#"<si><t>{wholeAbsent}</t></si>"#,
        r#"</sst>"#,
    );
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="People" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/sharedStrings.xml", XLSX_SHARED_TYPE),
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/sharedStrings.xml", shared.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ],
    )
}

/// A workbook whose one worksheet part is named `data.xml`: a fill finds its parts by the
/// `sheet<digits>` name, so this part is left alone and uncounted.
#[must_use]
pub fn xlsx_fill_odd_sheets() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/data.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_fill_package(
        "xl/worksheets/data.xml",
        &xlsx_fill_a1("{a}"),
        &content_types,
        &[],
    )
}

/// A workbook whose one cell holds `{.}`: the whole value map, where a single value is expected.
#[must_use]
pub fn xlsx_fill_dot() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_fill_package(
        "xl/worksheets/sheet1.xml",
        &xlsx_fill_a1("{.}"),
        &content_types,
        &[],
    )
}

/// The same `{.}`, in the shape the table's own pass rewrites: one cell indexing a shared string.
#[must_use]
pub fn xlsx_fill_dot_shared() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c></row></sheetData>"#,
        r#"</worksheet>"#,
    );
    let shared = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">"#,
        r#"<si><t>{.}</t></si>"#,
        r#"</sst>"#,
    );
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="People" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/sharedStrings.xml", XLSX_SHARED_TYPE),
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/sharedStrings.xml", shared.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ],
    )
}

/// A two-sheet workbook whose archive holds the second sheet first: the fill walks the parts in
/// archive order, so the names it reports missing are the archive's, not the workbook's.
#[must_use]
pub fn xlsx_fill_order() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="First" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Second" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/worksheets/sheet2.xml", XLSX_WORKSHEET_TYPE),
    ]);
    let first = xlsx_fill_a1("{a}");
    let second = xlsx_fill_a1("{b}");
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet2.xml", second.as_bytes()),
            ("xl/worksheets/sheet1.xml", first.as_bytes()),
        ],
    )
}

/// A workbook whose archive holds two records for one worksheet part: `sheet9.xml` is renamed in
/// the raw bytes to `sheet1.xml`, the name the workbook's relationship already uses. Both names
/// are ten bytes, so the archive's offsets stay valid, and an archive library keeps one entry per
/// name — the last content at the first position, which is the one a fill reads.
#[must_use]
pub fn xlsx_fill_duplicate() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let first = xlsx_fill_a1("first");
    let second = xlsx_fill_a1("{a}");
    let mut bytes = xlsx_fill_package(
        "xl/worksheets/sheet1.xml",
        &first,
        &content_types,
        &[("xl/worksheets/sheet9.xml", second.as_bytes())],
    );
    // The name is stated twice — in the local header and in the central directory — and both
    // spellings are ten bytes, so replacing it keeps the archive's recorded offsets valid.
    let mut at = 0;
    while let Some(found) = bytes[at..]
        .windows(10)
        .position(|window| window == b"sheet9.xml")
    {
        bytes[at + found..at + found + 10].copy_from_slice(b"sheet1.xml");
        at += found + 10;
    }
    bytes
}

/// A workbook with no `[Content_Types].xml` at all: the fill finds its parts by name, so the
/// package is filled like any other.
#[must_use]
pub fn xlsx_fill_no_content_types() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="People" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
        r#"</Relationships>"#,
    );
    let sheet = xlsx_fill_a1("{a}");
    package(&[
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])
}

/// A workbook whose two cells name the indexes of an array or string value map: `{0}` and `{1}`.
#[must_use]
pub fn xlsx_fill_numbered() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>{0}</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>{1}</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_fill_package("xl/worksheets/sheet1.xml", sheet, &content_types, &[])
}

/// A workbook whose crafted row numbers are the two a `u32` row state cannot advance past: a row
/// stating a number no `u32` holds and one stating exactly `u32::MAX`, each followed by a row that
/// states none. The fallback and the saturating add both keep the sample produced rather than taking
/// the process down; neither crafted row holds a placeholder, so no address is written.
#[must_use]
pub fn xlsx_fill_top_row() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>{a}</t></is></c></row>"#,
        r#"<row r="18446744073709551615"><c r="A2" t="inlineStr"><is><t>wide</t></is></c></row>"#,
        r#"<row><c t="inlineStr"><is><t>fallback</t></is></c></row>"#,
        r#"<row r="4294967295"><c r="A4" t="inlineStr"><is><t>top</t></is></c></row>"#,
        r#"<row><c t="inlineStr"><is><t>saturated</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_fill_package("xl/worksheets/sheet1.xml", sheet, &content_types, &[])
}

/// A workbook whose one cell is a whole-cell placeholder, for the number a request's own parser
/// rounds into a double.
#[must_use]
pub fn xlsx_fill_number() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_fill_package(
        "xl/worksheets/sheet1.xml",
        &xlsx_fill_a1("{n}"),
        &content_types,
        &[],
    )
}

/// A workbook whose sheet holds a formula cell beside two placeholders: `B1` is `{count}`, a
/// whole-cell number the fill writes as a real number cell, and `C1` is `B1*2`, whose cached value
/// the fill's refresh computes from the number it just wrote.
#[must_use]
pub fn xlsx_fill_formula() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1">"#,
        r#"<c r="A1" t="inlineStr"><is><t>{name}</t></is></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>{count}</t></is></c>"#,
        r#"<c r="C1"><f>B1*2</f></c>"#,
        r#"</row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>{city}</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    xlsx_fill_package("xl/worksheets/sheet1.xml", sheet, &content_types, &[])
}

/// A macro-enabled workbook: its main part is declared as the macro-enabled type and it carries a
/// macro project beside a package signature.
#[must_use]
pub fn xlsx_fill_macro() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)])
        .replace(XLSX_MAIN_TYPE, XLSX_MACRO_MAIN_TYPE);
    let declarations = [XLSX_VBA_DEFAULT, XLSX_SIGNATURE_OVERRIDE].concat();
    let content_types = xlsx_declaring(&content_types, &declarations);
    xlsx_fill_package(
        "xl/worksheets/sheet1.xml",
        &xlsx_fill_a1("{a}"),
        &content_types,
        &[
            ("xl/vbaProject.bin", &[0x00, 0x01, 0x02, 0x03, 0xff]),
            ("_xmlsignatures/sig1.xml", XLSX_SIGNATURE.as_bytes()),
        ],
    )
}

/// A workbook carrying a package signature part beside its placeholder.
#[must_use]
pub fn xlsx_fill_signed() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let content_types = xlsx_declaring(&content_types, XLSX_SIGNATURE_OVERRIDE);
    xlsx_fill_package(
        "xl/worksheets/sheet1.xml",
        &xlsx_fill_a1("{a}"),
        &content_types,
        &[("_xmlsignatures/sig1.xml", XLSX_SIGNATURE.as_bytes())],
    )
}

/// A workbook whose main part is declared as a template's type under a workbook's name.
#[must_use]
pub fn xlsx_fill_template_type() -> Vec<u8> {
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)])
        .replace(XLSX_MAIN_TYPE, XLSX_TEMPLATE_MAIN_TYPE);
    xlsx_fill_package(
        "xl/worksheets/sheet1.xml",
        &xlsx_fill_a1("{a}"),
        &content_types,
        &[],
    )
}

// ── render fixtures ─────────────────────────────────────────────────────────────────────────

/// The namespace bindings a spreadsheet drawing part is written with: the anchor's own, the
/// DrawingML one its shapes draw in, the chart one its chart frames name, and the relationship one
/// its blips name.
const XLSX_DRAWING_NAMESPACES: &str = concat!(
    r#"xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#,
);

/// An empty worksheet: the part each sheet of a workbook naming more sheets than a render draws
/// states, so the bound is reached by the sheet count alone.
const XLSX_EMPTY_SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#,
);

/// The embedded object's own frame: an `xdr:sp` whose first shape id is the `shapeId` the worksheet's
/// `<oleObject>` names, its fill the object's EMF preview. The census counts the object from its
/// part, so this frame is not a picture of its own.
const XLSX_OBJECT_FRAME: &str = concat!(
    r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="1025" name="Object 1"/><xdr:cNvSpPr/></xdr:nvSpPr>"#,
    r#"<xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm>"#,
    r#"<a:blipFill><a:blip r:embed="rId1"/></a:blipFill></xdr:spPr></xdr:sp>"#,
);

/// One `xdr:twoCellAnchor`: the box its `from` and `to` name in columns 1 to 3, the extent it states
/// beside them, and the shape that sits in it.
fn xlsx_anchor(from_row: u32, to_row: u32, shape: &str) -> String {
    format!(
        concat!(
            r#"<xdr:twoCellAnchor>"#,
            r#"<xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff>"#,
            r#"<xdr:row>{from}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>"#,
            r#"<xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff>"#,
            r#"<xdr:row>{to}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>"#,
            r#"<xdr:ext cx="1270000" cy="635000"/>{shape}<xdr:clientData/>"#,
            r#"</xdr:twoCellAnchor>"#,
        ),
        from = from_row,
        to = to_row,
        shape = shape,
    )
}

/// A chart frame whose `<c:chart>` names the relationship `rel`: a chart the drawing states.
fn xlsx_chart_frame(id: u32, rel: &str) -> String {
    format!(
        concat!(
            r#"<xdr:graphicFrame><xdr:nvGraphicFramePr>"#,
            r#"<xdr:cNvPr id="{id}" name="Chart {id}"/><xdr:cNvGraphicFramePr/>"#,
            r#"</xdr:nvGraphicFramePr>"#,
            r#"<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></xdr:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
            r#"<c:chart r:id="{rel}"/></a:graphicData></a:graphic></xdr:graphicFrame>"#,
        ),
        id = id,
        rel = rel,
    )
}

/// A SmartArt frame whose `<dgm:relIds>` names the relationship `rel`: the diagram's data part.
fn xlsx_diagram_frame(id: u32, rel: &str) -> String {
    format!(
        concat!(
            r#"<xdr:graphicFrame><xdr:nvGraphicFramePr>"#,
            r#"<xdr:cNvPr id="{id}" name="Diagram {id}"/><xdr:cNvGraphicFramePr/>"#,
            r#"</xdr:nvGraphicFramePr>"#,
            r#"<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></xdr:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram">"#,
            r#"<dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
            r#"r:dm="{rel}"/></a:graphicData></a:graphic></xdr:graphicFrame>"#,
        ),
        id = id,
        rel = rel,
    )
}

/// The `xdr:pic` an anchor draws the media part its relationship `rel` names in.
fn xlsx_anchor_picture(id: u32, name: &str, rel: &str) -> String {
    format!(
        concat!(
            r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="{name}"/>"#,
            r#"<xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr>"#,
            r#"<xdr:blipFill><a:blip r:embed="{rel}"/><a:stretch><a:fillRect/></a:stretch>"#,
            r#"</xdr:blipFill>"#,
            r#"<xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#,
        ),
        id = id,
        name = name,
        rel = rel,
    )
}

/// A workbook whose one sheet draws what a render cannot: an embedded object's own frame beside its
/// preview, a vector drawing, a vector part the package lacks, a raster part the package lacks and a
/// raster part it holds but no decoder can read — and holds a chart part no drawing names.
///
/// The object's part and the one EMF the drawing itself names are losses of the document, counted
/// once from the parts; the frames naming a part the package does not hold, and the rasters it cannot
/// embed, are the page's. The preview the object frame holds is the object, so it is not counted as a
/// second drawing.
#[must_use]
pub fn xlsx_media() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = format!(
        concat!(
            "{}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
            "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
            "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
            "<Default Extension=\"emf\" ContentType=\"image/x-emf\"/>",
            "<Default Extension=\"png\" ContentType=\"image/png\"/>",
            "<Override PartName=\"/xl/workbook.xml\" ContentType=\"{}\"/>",
            "<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{}\"/>",
            "<Override PartName=\"/xl/drawings/drawing1.xml\" ContentType=\"{}\"/>",
            "<Override PartName=\"/xl/charts/chart1.xml\" ContentType=\"{}\"/>",
            "</Types>",
        ),
        DECLARATION, XLSX_MAIN_TYPE, XLSX_WORKSHEET_TYPE, XLSX_DRAWING_TYPE, XLSX_CHART_TYPE,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Media</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>beside</t></is></c></row>"#,
        r#"</sheetData>"#,
        r#"<drawing r:id="rId1"/>"#,
        r#"<oleObjects><oleObject progId="Package" shapeId="1025" r:id="rId2"/></oleObjects>"#,
        r#"</worksheet>"#,
    );
    let sheet_rels = xlsx_rels(&[
        ("rId1", "drawing", "../drawings/drawing1.xml"),
        ("rId2", "oleObject", "../embeddings/oleObject1.bin"),
    ]);
    let drawing_rels = xlsx_rels(&[
        ("rId1", "image", "../media/image1.emf"),
        ("rId2", "image", "../media/vector.emf"),
        ("rId3", "image", "../media/gone.png"),
        ("rId4", "image", "../media/broken.png"),
        ("rId5", "image", "../media/missing.emf"),
        ("rId6", "chart", "../charts/gone.xml"),
        ("rId7", "diagramData", "../diagrams/data1.xml"),
    ]);
    let drawing = format!(
        "{DECLARATION}<xdr:wsDr {XLSX_DRAWING_NAMESPACES}>{}{}{}{}{}{}{}</xdr:wsDr>",
        xlsx_anchor(1, 1, XLSX_OBJECT_FRAME),
        xlsx_anchor(2, 2, &xlsx_anchor_picture(2, "Vector", "rId2")),
        xlsx_anchor(3, 3, &xlsx_anchor_picture(3, "Missing", "rId3")),
        xlsx_anchor(4, 4, &xlsx_anchor_picture(4, "Broken", "rId4")),
        xlsx_anchor(5, 5, &xlsx_anchor_picture(5, "Absent", "rId5")),
        xlsx_anchor(6, 6, &xlsx_chart_frame(6, "rId6")),
        xlsx_anchor(7, 7, &xlsx_diagram_frame(7, "rId7")),
    );
    let chart = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<c:chart><c:plotArea><c:barChart><c:barDir val="col"/>"#,
        r#"<c:ser><c:idx val="0"/><c:order val="0"/>"#,
        r#"<c:val><c:numRef><c:f>Data!$B$1</c:f>"#,
        r#"<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="1"/>"#,
        r#"<c:pt idx="0"><c:v>7</c:v></c:pt></c:numCache></c:numRef></c:val>"#,
        r#"</c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#,
    );
    let broken = broken_png();
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
            ("xl/drawings/drawing1.xml", drawing.as_bytes()),
            (
                "xl/drawings/_rels/drawing1.xml.rels",
                drawing_rels.as_bytes(),
            ),
            ("xl/embeddings/oleObject1.bin", b"an object's own bytes"),
            ("xl/media/image1.emf", b"a preview's own bytes"),
            ("xl/media/vector.emf", b"a vector drawing's own bytes"),
            ("xl/media/broken.png", &broken),
            ("xl/charts/chart1.xml", chart.as_bytes()),
        ],
    )
}

/// A workbook whose one column is stated wider than its page, holding a long integer right-aligned
/// past the page's own edge, and — on the next page, where the column after it is banded — a long
/// text in an ordinary column, drawn whole and so past the page's right edge. The column's own line
/// names the value it cuts; the value a column of ordinary width cuts is the page's gap.
#[must_use]
pub fn xlsx_wide() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Wide" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]);
    let content_types = xlsx_content_types(&[("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE)]);
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cols><col min="1" max="1" width="120" customWidth="1"/></cols>"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1234567890123456789012345678901234567890</v></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>a value an ordinary column draws whole and so past the "#,
        r#"page's own right edge, however much room the page leaves for it</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[("xl/worksheets/sheet1.xml", sheet.as_bytes())],
    )
}

/// A workbook naming more sheets than a render draws, each an empty worksheet and all visible: the
/// sheets past the bound are named rather than drawn — as many names as one report line lists, and a
/// count of the rest — and no cell is needed to reach them.
#[must_use]
pub fn xlsx_many_sheets() -> Vec<u8> {
    let count = crate::vocabulary::vocabulary().render.pages_max
        + crate::vocabulary::vocabulary().render.report_names_max
        + 3;
    let mut workbook = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
    ));
    let mut rels: Vec<(String, String)> = Vec::new();
    let mut overrides: Vec<(String, &str)> = Vec::new();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..count {
        let number = index + 1;
        workbook.push_str(&format!(
            r#"<sheet name="S{index}" sheetId="{number}" r:id="rId{number}"/>"#
        ));
        rels.push((
            format!("rId{number}"),
            format!("worksheets/sheet{number}.xml"),
        ));
        overrides.push((
            format!("/xl/worksheets/sheet{number}.xml"),
            XLSX_WORKSHEET_TYPE,
        ));
        parts.push((
            format!("xl/worksheets/sheet{number}.xml"),
            XLSX_EMPTY_SHEET.as_bytes().to_vec(),
        ));
    }
    workbook.push_str("</sheets></workbook>");
    let rel_entries: Vec<(&str, &str, &str)> = rels
        .iter()
        .map(|(id, target)| (id.as_str(), "worksheet", target.as_str()))
        .collect();
    let workbook_rels = xlsx_rels(&rel_entries);
    let content_type_entries: Vec<(&str, &str)> = overrides
        .iter()
        .map(|(part, kind)| (part.as_str(), *kind))
        .collect();
    let content_types = xlsx_content_types(&content_type_entries);
    let part_entries: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    xlsx_package_around(&workbook, &workbook_rels, &content_types, &part_entries)
}

/// A `p:grpSp` whose own extent is a millionth of the extent its children are drawn in, around
/// `inner`: two of them nested compose to a scale of one in a million million.
fn pptx_collapsed_group(inner: &str) -> String {
    format!(
        concat!(
            r#"<p:grpSp><p:grpSpPr><a:xfrm><a:off x="0" y="0"/>"#,
            r#"<a:ext cx="12700" cy="12700"/><a:chOff x="0" y="0"/>"#,
            r#"<a:chExt cx="12700000000" cy="12700000000"/></a:xfrm></p:grpSpPr>{inner}"#,
            r#"</p:grpSp>"#,
        ),
        inner = inner,
    )
}

/// A `p:sp` stating its own frame and one eighteen-point run: the shape a collapsed group scales to
/// a size below the tolerance a page places anything to.
fn pptx_framed_text_shape(id: u32, name: &str, text: &str) -> String {
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/>"#,
            r#"<p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="914400" y="914400"/>"#,
            r#"<a:ext cx="3657600" cy="914400"/></a:xfrm></p:spPr>"#,
            r#"<p:txBody><a:bodyPr/><a:lstStyle/>"#,
            r#"<a:p><a:r><a:rPr lang="en-US" sz="1800"/><a:t>{text}</a:t></a:r></a:p>"#,
            r#"</p:txBody></p:sp>"#,
        ),
        id = id,
        name = name,
        text = escape(text),
    )
}

/// A deck whose one slide holds a text shape inside two nested groups that each shrink their
/// children a millionfold: the run is drawn at eighteen million-millionths of a point, so the page
/// states the run it scaled to nothing rather than drawing it.
#[must_use]
pub fn pptx_collapsed() -> Vec<u8> {
    let shapes = pptx_collapsed_group(&pptx_collapsed_group(&pptx_framed_text_shape(
        2,
        "Collapsed",
        "Collapsed",
    )));
    let slide = PptxSlide::new(pptx_slide(&shapes));
    pptx_deck(&[slide], "", "", &[])
}

/// A deck whose presentation states a slide width and no height: the width is honoured and the
/// height is drawn at the default page's, and the report names the axis the deck left out.
#[must_use]
pub fn pptx_partial_size() -> Vec<u8> {
    let slides = [pptx_framed_text_shape(2, "Half a size", "Half a size")];
    let presentation = pptx_presentation_of(
        r#"<p:sldId id="256" r:id="rId3"/>"#,
        None,
        r#"<p:sldSz cx="9144000"/>"#,
    );
    let presentation_rels = pptx_presentation_rels_of(&["slides/slide1.xml"], false);
    let types = pptx_deck_types(
        PPTX_PRESENTATION_TYPE,
        PPTX_SLIDE_TYPE,
        &["ppt/slides/slide1.xml"],
        true,
        false,
        &[],
    );
    let mut parts = pptx_shell_parts(true);
    parts.push(("ppt/presentation.xml".to_owned(), presentation.into_bytes()));
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_owned(),
        presentation_rels.into_bytes(),
    ));
    pptx_push_slides(&mut parts, &slides, &pptx_slide_rels_with(false, ""));
    pptx_package_of(Some(&types), parts)
}

/// A Word body of three pages: one paragraph, an explicit page break, and so on, so each page's
/// header and footer can be told from the others'.
const DOCX_THREE_PAGES: &str = concat!(
    r#"<w:p><w:r><w:t xml:space="preserve">First page body</w:t></w:r></w:p>"#,
    r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Second page body</w:t></w:r></w:p>"#,
    r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#,
    r#"<w:p><w:r><w:t xml:space="preserve">Third page body</w:t></w:r></w:p>"#,
);

/// The section that states a different first page and references only the body's header and footer:
/// with `<w:evenAndOddHeaders/>` beside it, the first and the second page draw neither part.
const DOCX_HEADER_KINDS_SECTION: &str = concat!(
    r#"<w:sectPr><w:titlePg/>"#,
    r#"<w:headerReference w:type="default" r:id="rId2"/>"#,
    r#"<w:footerReference w:type="default" r:id="rId3"/>"#,
    r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
    r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" "#,
    r#"w:header="709" w:footer="709" w:gutter="0"/></w:sectPr>"#,
);

/// A Word document whose section states a first page of its own and whose settings draw the even
/// pages differently, while only the body's header and footer are referenced: the first page and
/// the even page draw neither, and the third page draws both.
#[must_use]
pub fn docx_header_kinds() -> Vec<u8> {
    let rels = docx_rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId2", "header", "header1.xml"),
        ("rId3", "footer", "footer1.xml"),
        ("rId4", "settings", "settings.xml"),
    ]);
    let content_types = docx_content_types(
        &[],
        &[
            ("/word/styles.xml", DOCX_STYLES_TYPE),
            ("/word/header1.xml", DOCX_HEADER_TYPE),
            ("/word/footer1.xml", DOCX_FOOTER_TYPE),
            ("/word/settings.xml", DOCX_SETTINGS_TYPE),
        ],
    );
    let header = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Body header</w:t></w:r></w:p></w:hdr>"#,
    );
    let footer = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Body footer</w:t></w:r></w:p></w:ftr>"#,
    );
    let settings = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:evenAndOddHeaders/></w:settings>"#,
    );
    docx_package_around(
        &format!("{DOCX_THREE_PAGES}{DOCX_HEADER_KINDS_SECTION}"),
        DOCX_NAMESPACES,
        &rels,
        &content_types,
        &[
            ("word/styles.xml", DOCX_STYLES.as_bytes()),
            ("word/header1.xml", header.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
        ],
    )
}

// ── the documents the page renderer's face choice is tested with ──────────────────────────────
//
// Every one of these is generated here, in code: a face a document embeds is built by
// `test_support::font::Builder` and wrapped the way Word wraps one, so a test that draws a script
// states the face it draws in rather than depending on what the machine has installed.

/// The section the script documents are drawn on: A4 with a narrow column, so a sentence with no
/// spaces in it has to be broken rather than laid out past the page.
const SCRIPT_SECTION: &str = concat!(
    r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
    r#"<w:pgMar w:top="1440" w:right="2880" w:bottom="1440" w:left="2880"/></w:sectPr>"#,
);

/// The body markup of one paragraph holding `text`, every run naming `family` for all three slots,
/// with `properties` stated on the paragraph.
fn docx_script_body(text: &str, family: Option<&str>, properties: &str) -> String {
    let fonts = family.map_or_else(String::new, |family| {
        format!(
            r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{family}"/>"#
        )
    });
    format!(
        r#"<w:p><w:pPr>{properties}</w:pPr><w:r><w:rPr>{fonts}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r></w:p>{SCRIPT_SECTION}"#
    )
}

/// A face that draws every character of `characters` with its own glyph, five hundred units wide,
/// and a space it places and never draws.
///
/// The face a test states rather than the one a machine installs: a test that needs a character to
/// be drawable, or a family name to be held, builds it here and hands it to
/// [`Faces::of`](crate::test_support::Faces::of).
#[must_use]
pub fn drawing_face(family: &str, characters: &str) -> Vec<u8> {
    drawing_face_with(family, characters, &SQUARE_OUTLINE)
}

/// The same face drawn with a stated outline instead of the square: two documents whose faces differ
/// only in the shape they draw are what a test needs to say a picture is the face's own.
#[must_use]
pub fn drawing_face_with(family: &str, characters: &str, outline: &[u8]) -> Vec<u8> {
    crate::test_support::font::face_with(family, characters, outline).build()
}

/// The same face, stated as a CFF-flavoured one: a program the renderer embeds as a bare CFF program
/// under `/FontFile3`, drawn through a `CIDFontType0` descendant.
#[must_use]
pub fn drawing_face_cff(family: &str, characters: &str) -> Vec<u8> {
    crate::test_support::font::face(family, characters).build_cff()
}

/// The key a fixture states for the face it embeds, as a GUID's sixteen bytes.
const FIXTURE_KEY: [u8; 16] = [
    0x63, 0xB5, 0x1F, 0x81, 0xC8, 0x68, 0x11, 0xD0, 0x99, 0x9C, 0x00, 0xC0, 0x4F, 0xD6, 0x55, 0xE1,
];

/// The text a package states a font key by: the GUID's sixteen bytes in order, hyphenated.
fn guid_text(key: &[u8; 16]) -> String {
    let digits: String = key.iter().map(|byte| format!("{byte:02X}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &digits[0..8],
        &digits[8..12],
        &digits[12..16],
        &digits[16..20],
        &digits[20..32],
    )
}

/// One member a package carries for a face: the element that states it, its bytes and the key the
/// package states for them.
type Member = (&'static str, Vec<u8>, Option<[u8; 16]>);

/// A face a package embeds: its family and the members it carries for it.
type EmbeddedFace = (&'static str, Vec<Member>);

/// A Word package whose body is `body` and which embeds `fonts`, each a family name and the members
/// the package carries for it, written the way Word writes an embedded font.
fn docx_embedding(body: &str, fonts: &[EmbeddedFace]) -> Vec<u8> {
    let mut table = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    ));
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    ));
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut number = 0_usize;
    for (family, members) in fonts {
        table.push_str(&format!(r#"<w:font w:name="{family}">"#));
        for (element, bytes, key) in members {
            number += 1;
            let id = format!("rIdFont{number}");
            let target = format!("fonts/font{number}.odttf");
            let stated = key.map_or_else(String::new, |key| {
                format!(r#" w:fontKey="{{{}}}""#, guid_text(&key))
            });
            table.push_str(&format!(r#"<{element} r:id="{id}"{stated}/>"#));
            rels.push_str(&format!(
                r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/font" Target="{target}"/>"#
            ));
            parts.push((format!("word/{target}"), bytes.clone()));
        }
        table.push_str("</w:font>");
    }
    table.push_str("</w:fonts>");
    rels.push_str("</Relationships>");
    let mut all = parts;
    all.push(("word/fontTable.xml".to_owned(), table.into_bytes()));
    all.push((
        "word/_rels/fontTable.xml.rels".to_owned(),
        rels.into_bytes(),
    ));
    let borrowed: Vec<(&str, &[u8])> = all
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    docx_package_around(
        body,
        DOCX_NAMESPACES,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &borrowed,
    )
}

/// A Word document whose one paragraph is Arabic and states itself right-to-left: the paragraph a
/// page draws from its right edge, with its runs reversed inside it.
#[must_use]
pub fn docx_arabic() -> Vec<u8> {
    docx_fill_body(&docx_script_body("مرحبا بالعالم", None, "<w:bidi/>"))
}

/// A Word document whose one paragraph is Hebrew: it states no direction, so its first strong
/// character's decides it.
#[must_use]
pub fn docx_hebrew() -> Vec<u8> {
    docx_fill_body(&docx_script_body("שלום עולם", None, ""))
}

/// A Word document of one paragraph that mixes directions: Latin first and a Hebrew run after it,
/// which is what puts the Hebrew's own letters in reverse inside the line.
#[must_use]
pub fn docx_mixed_direction() -> Vec<u8> {
    docx_fill_body(&docx_script_body(
        "abc \u{05D0}\u{05D1}\u{05D2} def",
        None,
        "",
    ))
}

/// A Word document whose Chinese sentence has no spaces in it: it is drawn by the face the package
/// embeds and broken between its characters, because a line cannot break at a space that is not
/// there.
#[must_use]
pub fn docx_chinese() -> Vec<u8> {
    // Three times the column's width, so the sentence has to be broken between its characters.
    let text = "中文段落需要在一行之内断开否则它会跑出页面边缘所以必须逐字断开".repeat(3);
    let family = "Fixture Han";
    let face = drawing_face(family, &text);
    let body = docx_script_body(&text, Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose Thai word is longer than its column and whose script's boundaries need a
/// dictionary this engine has not: the page draws the word as it stands and says so.
///
/// Its face draws a narrow bar where the Chinese one draws a square, so a picture states which face
/// drew it rather than only how much text it held.
#[must_use]
pub fn docx_thai() -> Vec<u8> {
    // One word with no spaces in it, wider than the column: it cannot be broken at a space and this
    // engine has no dictionary for the boundaries Thai does break at.
    let text = "ภาษาไทยไม่มีช่องว่างระหว่างคำดังนั้นคำนี้จึงยาวกว่าคอลัมน์ที่มันอยู่ในเอกสารนี้มาก".repeat(2);
    let family = "Fixture Thai";
    let face = drawing_face_with(family, &text, &TALL_OUTLINE);
    let body = docx_script_body(&text, Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose Devanagari syllable is drawn by the face the package embeds, which states
/// the script's own layout: the syllable is one unit of the shaper, so it never splits across faces.
///
/// The consonant's glyph is twice the mark's height, so a picture states the order the shaper put
/// them in: the pre-base sign is drawn first, and the taller ink stands to its right.
#[must_use]
pub fn docx_devanagari() -> Vec<u8> {
    let text = "कि";
    let family = "Fixture Devanagari";
    let face = crate::test_support::font::Builder::new(family)
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 500, &TALL_OUTLINE)
        .map('क', 2)
        .glyph(3, 500, &SQUARE_OUTLINE)
        .map('ि', 3)
        .gsub(&crate::test_support::layout::gsub(*b"deva", &[], &[]))
        .build();
    let body = docx_script_body(text, Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose run is a base character and a combining mark over it, drawn by the face
/// the package embeds: the mark's place is the face's own anchor rather than the pen's.
#[must_use]
pub fn docx_combining_mark() -> Vec<u8> {
    let family = "Fixture Mark";
    let face = crate::test_support::font::Builder::new(family)
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 500, &SQUARE_OUTLINE)
        .map('e', 2)
        .glyph(3, 0, &TALL_OUTLINE)
        .map('\u{0301}', 3)
        .gpos(&crate::test_support::layout::gpos(
            *b"latn",
            &[(b"mark", &[0])],
            &[crate::test_support::layout::Lookup {
                flag: 0,
                subtables: vec![crate::test_support::layout::Subtable::MarkBase {
                    marks: vec![3],
                    bases: vec![2],
                    mark_anchors: vec![(1, 120, 0)],
                    base_anchors: vec![Some((250, 500))],
                }],
            }],
        ))
        .gdef(&crate::test_support::layout::gdef(&[(2, 1), (3, 3)]))
        .build();
    let body = docx_script_body("e\u{0301}", Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// The Arabic letters the pair of documents below states, each with the glyph its isolated form is
/// drawn by and the glyph its joined form is: a joined form is narrower than an isolated one, as a
/// real face's is, which is what makes the two pictures comparable.
const ARABIC_LETTERS: [(char, u16, u16); 5] = [
    ('\u{0645}', 2, 3),
    ('\u{0631}', 4, 5),
    ('\u{062D}', 6, 7),
    ('\u{0628}', 8, 9),
    ('\u{0627}', 10, 11),
];

/// The face the Arabic pair embeds: the same glyphs, with the joining forms' substitutions stated
/// only when `joining` is asked for.
fn arabic_face(family: &str, joining: bool) -> Vec<u8> {
    let mut builder = crate::test_support::font::Builder::new(family)
        .glyph(1, 250, &[])
        .map(' ', 1);
    for (character, isolated, joined) in ARABIC_LETTERS {
        builder = builder
            .glyph(isolated, 500, &SQUARE_OUTLINE)
            .glyph(joined, 300, &SQUARE_OUTLINE)
            .map(character, isolated);
    }
    if joining {
        let isolated: Vec<u16> = ARABIC_LETTERS
            .iter()
            .map(|(_, isolated, _)| *isolated)
            .collect();
        let joined: Vec<u16> = ARABIC_LETTERS
            .iter()
            .map(|(_, _, joined)| *joined)
            .collect();
        let lookup = || crate::test_support::layout::Lookup {
            flag: 0,
            subtables: vec![crate::test_support::layout::Subtable::Single {
                glyphs: isolated.clone(),
                substitutes: joined.clone(),
            }],
        };
        builder = builder.gsub(&crate::test_support::layout::gsub(
            *b"arab",
            &[(b"init", &[0]), (b"medi", &[1]), (b"fina", &[2])],
            &[lookup(), lookup(), lookup()],
        ));
    }
    builder.build()
}

/// One Arabic word, stated right-to-left, drawn by the face the package embeds: its letters take
/// their joined forms, so the run is narrower than the same letters drawn apart.
#[must_use]
pub fn docx_arabic_word() -> Vec<u8> {
    let family = "Fixture Arabic Joined";
    let face = arabic_face(family, true);
    let body = docx_script_body("مرحبا", Some(family), "<w:bidi/>");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// The same word, the same face's glyphs, and the same advances: the face states no joining table, so
/// each letter is drawn in its isolated form where it stands. The pair is what states, in a picture,
/// that the page joined the word rather than drawing its letters apart — the only difference between
/// the two documents is the table.
#[must_use]
pub fn docx_arabic_unjoined() -> Vec<u8> {
    let family = "Fixture Arabic Unjoined";
    let face = arabic_face(family, false);
    let body = docx_script_body("مرحبا", Some(family), "<w:bidi/>");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// The combining-mark document's own face with no mark table at all: the mark is drawn where the pen
/// reached instead of at the face's anchor, so the pair of pictures states that the anchored page put
/// the mark over its base rather than beside it.
#[must_use]
pub fn docx_combining_mark_unanchored() -> Vec<u8> {
    let family = "Fixture Mark";
    let face = crate::test_support::font::Builder::new(family)
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 500, &SQUARE_OUTLINE)
        .map('e', 2)
        .glyph(3, 0, &TALL_OUTLINE)
        .map('\u{0301}', 3)
        .build();
    let body = docx_script_body("e\u{0301}", Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose own face the package carries, obfuscated with the key it states: the run
/// names the family the font table states, and the page draws it in that face.
#[must_use]
pub fn docx_embedded_face() -> Vec<u8> {
    let family = "Fixture Own";
    let face = drawing_face(family, "Own face");
    let obfuscated = crate::test_support::font::obfuscate_word(&face, &FIXTURE_KEY);
    let body = docx_script_body("Own face", Some(family), "");
    docx_embedding(
        &body,
        &[(
            family,
            vec![("w:embedRegular", obfuscated, Some(FIXTURE_KEY))],
        )],
    )
}

/// A Word document whose font table names a member the package holds and the member is not a font:
/// the set cannot read it and the document's notes say so.
#[must_use]
pub fn docx_unreadable_face() -> Vec<u8> {
    let family = "Fixture Broken";
    let body = docx_script_body("Broken face", Some(family), "");
    docx_embedding(
        &body,
        &[(
            family,
            vec![("w:embedRegular", b"not a font".to_vec(), None)],
        )],
    )
}

/// A Word document whose embedded symbol face cannot be read: a symbol run names it and the page's
/// face report says the face could not be read.
#[must_use]
pub fn docx_unreadable_symbol_face() -> Vec<u8> {
    let family = "Wingdings";
    let mut face = crate::test_support::font::Builder::new(family)
        .glyph(1, 500, &SQUARE_OUTLINE)
        .map('\u{F0FE}', 1)
        .build();
    let tables = usize::from(u16::from_be_bytes([face[4], face[5]]));
    for index in 0..tables {
        let entry = 12 + index * 16;
        if &face[entry..entry + 4] == b"cmap" {
            let offset = u32::from_be_bytes(
                face[entry + 8..entry + 12]
                    .try_into()
                    .expect("a table offset"),
            ) as usize;
            face[offset + 2..offset + 4].fill(0);
            break;
        }
    }
    let body = format!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r></w:p>{SCRIPT_SECTION}"#
    );
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose embedded face states no units to the em: a face no text can be measured in,
/// which the page names rather than dividing a line by zero.
#[must_use]
pub fn docx_zero_em() -> Vec<u8> {
    let family = "Fixture Zero Em";
    let face = crate::test_support::font::Builder::new(family)
        .units_per_em(0)
        .glyph(1, 500, &SQUARE_OUTLINE)
        .map('a', 1)
        .build();
    let body = docx_script_body("aaaa", Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose Arabic run is drawn by a face the package embeds and which states no
/// Arabic layout: the page draws the text as it stands and says so.
#[must_use]
pub fn docx_unshaped_arabic() -> Vec<u8> {
    let text = "مرحبا";
    let family = "Fixture Plain Arabic";
    let face = drawing_face(family, text);
    let body = docx_script_body(text, Some(family), "<w:bidi/>");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose run is drawn by a face the package embeds and which draws with CFF
/// outlines: the page embeds the charstrings as a bare CFF program under `/FontFile3`.
#[must_use]
pub fn docx_cff_face() -> Vec<u8> {
    let text = "Cff face";
    let family = "Fixture CFF";
    let face = drawing_face_cff(family, text);
    let body = docx_script_body(text, Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose run states italic: the default family's counterpart carries an italic
/// member, so the run is drawn in that member and says nothing about its slant.
#[must_use]
pub fn docx_italic() -> Vec<u8> {
    docx_fill_body(r#"<w:p><w:r><w:rPr><w:i/></w:rPr><w:t>Italic text</w:t></w:r></w:p>"#)
}

/// A Word document naming a family it embeds nothing for, so the page is drawn in the face that
/// stands in for it: the metric-compatible counterpart the crate carries, at the family's own
/// advances, which is what makes the lines break where the reference's do.
fn docx_named_face(family: &str, prose: &str) -> Vec<u8> {
    let fonts = format!(r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:cs="{family}"/>"#);
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:rPr>{fonts}<w:sz w:val="32"/></w:rPr>"#,
            r#"<w:t xml:space="preserve">{prose}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:rPr>{fonts}</w:rPr>"#,
            r#"<w:t xml:space="preserve">{prose}</w:t></w:r></w:p>"#,
            "{section}",
        ),
        fonts = fonts,
        prose = prose,
        section = SCRIPT_SECTION,
    );
    // The document states its own defaults, as an editor writes one: the face every run of it is
    // measured in when it names none, and the size. A document that states none leaves the
    // paragraph mark's face to each side's own default, which is no witness for a named family.
    let styles = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:docDefaults><w:rPrDefault><w:rPr>{fonts}<w:sz w:val="22"/></w:rPr>"#,
            r#"</w:rPrDefault></w:docDefaults></w:styles>"#,
        ),
        fonts = fonts,
    );
    docx_package_around(
        &body,
        DOCX_NAMESPACES,
        &docx_rels(&[("rId1", "styles", "styles.xml")]),
        &docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]),
        &[("word/styles.xml", styles.as_bytes())],
    )
}

/// The prose of a document naming a family the crate draws in its counterpart: long enough to break
/// where the counterpart's advances put the break.
const NAMED_FACE_PROSE: &str = "A paragraph long enough to reach the end of its column and break \
     where the face's own advances put the break, so a page states whether the counterpart keeps the \
     family's metrics: every line here is measured in the face that stands in for the one named.";

/// A Word document naming Calibri, which the crate draws in Carlito.
#[must_use]
pub fn docx_named_calibri() -> Vec<u8> {
    docx_named_face("Calibri", NAMED_FACE_PROSE)
}

/// A Word document naming Courier New, which the crate draws in Liberation Mono: a fixed-pitch
/// family stays fixed-pitch, so its lines break at the column and not where a proportional face
/// would.
#[must_use]
pub fn docx_named_courier() -> Vec<u8> {
    docx_named_face("Courier New", NAMED_FACE_PROSE)
}

/// A Word document naming Cambria, which the crate draws in Caladea: the serif counterpart no
/// recorded document exercises.
#[must_use]
pub fn docx_named_cambria() -> Vec<u8> {
    docx_named_face("Cambria", NAMED_FACE_PROSE)
}

/// A Word document whose bold and italic runs are drawn in a face that states neither member: the
/// page draws the weight as a stroke and the text as a lean, and says so.
#[must_use]
pub fn docx_synthetic() -> Vec<u8> {
    let fonts = r#"<w:rFonts w:ascii="Noto Sans" w:hAnsi="Noto Sans"/>"#;
    docx_fill_body(&format!(
        concat!(
            r#"<w:p><w:r><w:rPr>{fonts}<w:b/></w:rPr><w:t>Bold text</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:rPr>{fonts}<w:i/></w:rPr><w:t>Italic text</w:t></w:r></w:p>"#,
        ),
        fonts = fonts,
    ))
}

/// A Word document whose Chinese text names a family the set holds nothing for, and whose East
/// Asian slot has no class stand-in: the page draws the box of the first face it can read in place
/// of every character and names the face that drew the script.
#[must_use]
pub fn docx_absent_face() -> Vec<u8> {
    docx_fill_body(&docx_script_body("中文段落", Some("MS Mincho"), ""))
}

/// A Word document whose combining mark is a glyph the face maps and cannot draw: the page says the
/// face carries it only as a picture it cannot place, and draws the box at the missing glyph's
/// advance.
#[must_use]
pub fn docx_no_outline() -> Vec<u8> {
    let family = "Fixture Blank Mark";
    // The base is a private-use character no other face has, so the embedded face is the one the
    // choice lands on even though it can draw only half the unit.
    let face = crate::test_support::font::Builder::new(family)
        // The face's own missing glyph: the box the page draws for a character it cannot outline,
        // at the advance the face gives that glyph.
        .glyph(0, 500, &[])
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 500, &SQUARE_OUTLINE)
        .map('\u{E000}', 2)
        // Mapped, with an empty outline: the face carries the mark and cannot draw it.
        .glyph(3, 500, &[])
        .map('\u{0308}', 3)
        .build();
    let body = docx_script_body("\u{E000}\u{0308}", Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose embedded face states no outline for its own missing glyph, and whose text
/// is a character no face has: the page draws the box itself, at the advance the face gives it.
#[must_use]
pub fn docx_empty_notdef() -> Vec<u8> {
    let family = "Fixture Empty Notdef";
    let face = crate::test_support::font::Builder::new(family)
        // The face's own missing glyph: an advance and no outline.
        .glyph(0, 500, &[])
        .glyph(1, 250, &[])
        .map(' ', 1)
        .build();
    let body = docx_script_body("\u{10FFFD}", Some(family), "");
    docx_embedding(&body, &[(family, vec![("w:embedRegular", face, None)])])
}

/// A Word document whose run names the Latin face for an Arabic line, at a size that makes the run
/// the tallest thing on its line: the family is one the set holds and cannot draw the text, so the
/// line stands on the Arabic face's height and the page says the run does not name the face it
/// stands on.
#[must_use]
pub fn docx_line_face() -> Vec<u8> {
    docx_fill_body(concat!(
        r#"<w:p><w:r><w:rPr><w:rFonts w:cs="Noto Sans"/><w:sz w:val="28"/></w:rPr>"#,
        r"<w:t>مرحبا</w:t></w:r></w:p>",
    ))
}

/// A Word document whose Devanagari run names a carried Latin family: the family is held and has no
/// glyphs for the script, so the page names the face that drew it.
#[must_use]
pub fn docx_script_face() -> Vec<u8> {
    docx_fill_body(&docx_script_body("कि", Some("Liberation Serif"), ""))
}

// ── equations ────────────────────────────────────────────────────────────────────────────────

/// A Word package whose body states an equation: the same body a fill case builds, with the math
/// namespace the equation's markup is written in.
fn docx_math_body(body: &str) -> Vec<u8> {
    let namespaces = format!(
        r#"{DOCX_NAMESPACES} xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#
    );
    docx_package_around(
        body,
        &namespaces,
        &docx_rels(&[]),
        &docx_content_types(&[], &[]),
        &[],
    )
}

/// A Word document whose paragraph holds a fraction beside its text: the numerator, the bar and the
/// denominator are drawn where the markup states them.
#[must_use]
pub fn docx_math_fraction() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><w:r><w:t>Value </w:t></w:r>"#,
        r#"<m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num>"#,
        r#"<m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath>"#,
        r#"<w:r><w:t> is</w:t></w:r></w:p>"#,
    ))
}

/// A Word document whose paragraph holds a sum with its limits: the operator grows and its subscript
/// and superscript stand under and over it.
#[must_use]
pub fn docx_math_sum() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMath><m:nary><m:naryPr><m:chr m:val="∑"/><m:limLoc m:val="undOvr"/></m:naryPr>"#,
        r#"<m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup>"#,
        r#"<m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary></m:oMath></w:p>"#,
    ))
}

/// A Word document whose paragraphs hold a square root and a cube root: the check mark and the
/// vinculum cover what the radical states, and a degree the markup states is drawn over the check
/// mark.
#[must_use]
pub fn docx_math_radical() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMath><m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>"#,
        r#"<m:e><m:r><m:t>x+1</m:t></m:r></m:e></m:rad></m:oMath></w:p>"#,
        // A radical with a degree: the linear form states it as `\sqrt[3]{y}`, and the degree is
        // drawn above the check mark, over what the radical covers.
        r#"<w:p><m:oMath><m:rad><m:radPr><m:degHide m:val="0"/></m:radPr>"#,
        r#"<m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>y</m:t></m:r></m:e></m:rad>"#,
        r#"</m:oMath></w:p>"#,
    ))
}

/// A Word document whose paragraph holds a bracketed matrix: its rows and columns are placed as the
/// markup states, and the delimiters grow to the rows.
#[must_use]
pub fn docx_math_matrix() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMath><m:d><m:dPr><m:begChr m:val="["/><m:endChr m:val="]"/></m:dPr><m:e><m:m>"#,
        r#"<m:mr><m:e><m:r><m:t>1</m:t></m:r></m:e><m:e><m:r><m:t>0</m:t></m:r></m:e></m:mr>"#,
        r#"<m:mr><m:e><m:r><m:t>0</m:t></m:r></m:e><m:e><m:r><m:t>1</m:t></m:r></m:e></m:mr>"#,
        r#"</m:m></m:e></m:d></m:oMath></w:p>"#,
    ))
}

/// A Word document whose paragraph holds a base with both scripts: the superscript rises and the
/// subscript drops.
#[must_use]
pub fn docx_math_scripts() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMath><m:sSubSup><m:e><m:r><m:t>x</m:t></m:r></m:e>"#,
        r#"<m:sub><m:r><m:t>i</m:t></m:r></m:sub><m:sup><m:r><m:t>2</m:t></m:r></m:sup>"#,
        r#"</m:sSubSup></m:oMath></w:p>"#,
    ))
}

/// A Word document whose paragraph holds an accented base and a barred one.
#[must_use]
pub fn docx_math_accents() -> Vec<u8> {
    docx_math_body(&format!(
        concat!(
            r#"<w:p><m:oMath><m:acc><m:accPr><m:chr m:val="{}"/></m:accPr>"#,
            r#"<m:e><m:r><m:t>x</m:t></m:r></m:e></m:acc>"#,
            r#"<m:bar><m:barPr><m:pos m:val="top"/></m:barPr>"#,
            r#"<m:e><m:r><m:t>y</m:t></m:r></m:e></m:bar></m:oMath></w:p>"#,
        ),
        '\u{302}',
    ))
}

/// A Word document whose paragraph is a display equation stating two equations, centred: each stands
/// on a line of its own.
#[must_use]
pub fn docx_math_display() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMathPara><m:oMathParaPr><m:jc m:val="center"/></m:oMathParaPr>"#,
        r#"<m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num>"#,
        r#"<m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>"#,
        r#"<m:oMath><m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>"#,
        r#"<m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>"#,
        r#"</m:oMathPara></w:p>"#,
    ))
}

/// A Word document whose paragraph holds the constructs a technical page carries beside fractions and
/// radicals: an equation array, a function, a lower and an upper limit, a group character, a box, a
/// bordered box, a phantom and pre-scripts.
#[must_use]
pub fn docx_math_constructs() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMath>"#,
        r#"<m:eqArr><m:e><m:r><m:t>a</m:t></m:r></m:e><m:e><m:r><m:t>b</m:t></m:r></m:e></m:eqArr>"#,
        r#"<m:func><m:fName><m:r><m:t>sin</m:t></m:r></m:fName><m:e><m:r><m:t>x</m:t></m:r></m:e></m:func>"#,
        r#"<m:limLow><m:e><m:r><m:t>lim</m:t></m:r></m:e><m:lim><m:r><m:t>0</m:t></m:r></m:lim></m:limLow>"#,
        r#"<m:limUpp><m:e><m:r><m:t>lim</m:t></m:r></m:e><m:lim><m:r><m:t>1</m:t></m:r></m:lim></m:limUpp>"#,
        r#"<m:groupChr><m:groupChrPr><m:chr m:val="⏟"/><m:pos m:val="bot"/></m:groupChrPr>"#,
        r#"<m:e><m:r><m:t>z</m:t></m:r></m:e></m:groupChr>"#,
        r#"<m:box><m:e><m:r><m:t>p</m:t></m:r></m:e></m:box>"#,
        r#"<m:borderBox><m:e><m:r><m:t>q</m:t></m:r></m:e></m:borderBox>"#,
        r#"<m:phant><m:e><m:r><m:t>r</m:t></m:r></m:e></m:phant>"#,
        r#"<m:sPre><m:sub><m:r><m:t>s</m:t></m:r></m:sub><m:sup><m:r><m:t>t</m:t></m:r></m:sup>"#,
        r#"<m:e><m:r><m:t>u</m:t></m:r></m:e></m:sPre>"#,
        // A radical with a degree: the linear form states it as `\sqrt[3]{d}`, which the reading's
        // own brackets must not end.
        r#"<m:rad><m:radPr><m:degHide m:val="0"/></m:radPr>"#,
        r#"<m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>d</m:t></m:r></m:e></m:rad>"#,
        r#"</m:oMath></w:p>"#,
    ))
}

/// A Word document whose equation is nested past the bound the layout walks: what it can draw is
/// drawn, and the page names the construct it could not reach.
#[must_use]
pub fn docx_math_deep() -> Vec<u8> {
    let mut math = String::from(r#"<m:r><m:t>x</m:t></m:r>"#);
    for _ in 0..40 {
        math = format!(r#"<m:f><m:num>{math}</m:num><m:den><m:r><m:t>1</m:t></m:r></m:den></m:f>"#);
    }
    docx_math_body(&format!(r#"<w:p><m:oMath>{math}</m:oMath></w:p>"#))
}

/// A Word document whose equation holds more characters than the reading's linear form prints: the
/// reading states the equation and says it was cut short.
#[must_use]
pub fn docx_math_long() -> Vec<u8> {
    let text = "a".repeat(4100);
    docx_math_body(&format!(
        r#"<w:p><m:oMath><m:r><m:t>{text}</m:t></m:r></m:oMath></w:p>"#
    ))
}

/// A Word document whose equation runs state the style the markup gives them: a plain run, an italic
/// one, one that states no italic, and one at a larger size and bold.
#[must_use]
pub fn docx_math_style() -> Vec<u8> {
    docx_math_body(concat!(
        r#"<w:p><m:oMath><m:r><m:rPr><m:sty m:val="p"/></m:rPr><m:t>plain</m:t></m:r></m:oMath></w:p>"#,
        r#"<w:p><m:oMath><m:r><m:rPr><m:sty m:val="i"/></m:rPr><m:t>leaning</m:t></m:r></m:oMath></w:p>"#,
        r#"<w:p><m:oMath><m:r><m:rPr><m:nor/></m:rPr><m:t>roman</m:t></m:r></m:oMath></w:p>"#,
        r#"<w:p><m:oMath><m:r><m:rPr/><w:rPr><w:sz w:val="40"/><w:b/></w:rPr><m:t>big</m:t></m:r></m:oMath></w:p>"#,
    ))
}

/// A Word document whose body part nests past the bound a part may hold: what stands above the bound
/// is drawn, and the document names the part rather than answering a file it could not read.
#[must_use]
pub fn docx_deep_part() -> Vec<u8> {
    let bound = crate::vocabulary::vocabulary().limits.xml_element_depth_max;
    let mut body = String::from("<w:p><w:r><w:t>shallow</w:t></w:r></w:p>");
    for _ in 0..bound {
        body.push_str("<w:p>");
    }
    body.push_str("<w:r><w:t>deep</w:t></w:r>");
    for _ in 0..bound {
        body.push_str("</w:p>");
    }
    docx_fill_body(&body)
}

/// A Word document whose equations stand where the body does not: one in the header and one in a
/// footnote. The same construct the body carries is read and drawn wherever the document puts it.
#[must_use]
pub fn docx_math_story() -> Vec<u8> {
    let math_namespace = r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
    let header = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" {}>"#,
            r#"<w:p><w:r><w:t>Head </w:t></w:r><m:oMath><m:rad><m:radPr><m:degHide m:val="1"/>"#,
            r#"</m:radPr><m:deg/><m:e><m:r><m:t>h</m:t></m:r></m:e></m:rad></m:oMath></w:p>"#,
            r#"</w:hdr>"#,
        ),
        math_namespace,
    );
    let footnotes = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" {}>"#,
            r#"<w:footnote w:id="1"><w:p><w:r><w:t>Note </w:t></w:r><m:oMath><m:f>"#,
            r#"<m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den>"#,
            r#"</m:f></m:oMath></w:p></w:footnote></w:footnotes>"#,
        ),
        math_namespace,
    );
    let body = concat!(
        r#"<w:p><w:r><w:t>Body</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr>"#,
        r#"<w:footnoteReference w:id="1"/></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId3"/></w:sectPr>"#,
    );
    docx_package_around(
        body,
        &format!("{DOCX_NAMESPACES} {math_namespace}"),
        &docx_rels(&[
            ("rId3", "header", "header1.xml"),
            ("rId5", "footnotes", "footnotes.xml"),
        ]),
        &docx_content_types(
            &[],
            &[
                ("/word/header1.xml", DOCX_HEADER_TYPE),
                ("/word/footnotes.xml", DOCX_FOOTNOTES_TYPE),
            ],
        ),
        &[
            ("word/header1.xml", header.as_bytes()),
            ("word/footnotes.xml", footnotes.as_bytes()),
        ],
    )
}

/// A deck of two slides whose equations a page draws and a reading states.
///
/// The first slide's body holds an equation and the fallback a producer wrote for an older reader —
/// the newer branch is read and drawn, and the fallback's text is not page text — an inline equation
/// between words, a display paragraph of two equations, and one the deck justifies to the right:
/// each equation stands on a line of its own, where its own markup puts it. The second slide holds
/// the choices a page chooses between (a choice this arm cannot render is drawn by its fallback
/// once, and a choice that prints something draws neither a later choice nor its fallback), two
/// equations on one line with text between them, an equation too wide for the room the words before
/// it leave, and one whose layout draws nothing at all. A table beside that body holds a fraction in
/// its one cell: an equation is drawn and read there too.
#[must_use]
pub fn pptx_math() -> Vec<u8> {
    let table = pptx_table_frame(
        3,
        "Table",
        1,
        &format!(
            concat!(
                r#"<a:tr h="{}"><a:tc><a:txBody><a:bodyPr/><a:p><a14:m><m:oMath><m:f>"#,
                r#"<m:num><m:r><m:t>t</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den>"#,
                r#"</m:f></m:oMath></a14:m></a:p></a:txBody></a:tc></a:tr>"#,
            ),
            PPTX_ROW_HEIGHT,
        ),
    )
    // The table stands below the slide's top edge and to its right: a fraction in a cell reaches
    // above the line it is drawn on, so a frame at the page's own corner would put it off the page.
    .replace(
        r#"<a:off x="0" y="0"/>"#,
        r#"<a:off x="4000000" y="200000"/>"#,
    );
    // The body's equations: one that a producer wraps for a reader without math, an inline one
    // between words, a display paragraph of two with its own justification, and one justified right.
    let equations = format!(
        concat!(
            r#"<a:p><mc:AlternateContent><mc:Choice Requires="a14"><a14:m>"#,
            r#"<m:oMathPara><m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num>"#,
            r#"<m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath></m:oMathPara>"#,
            r#"</a14:m></mc:Choice><mc:Fallback><a:r><a:t>fallback</a:t></a:r></mc:Fallback>"#,
            r#"</mc:AlternateContent></a:p>"#,
            r#"<a:p><a:r><a:t>The value </a:t></a:r><a14:m><m:oMath>"#,
            r#"<m:r><m:t>x+1</m:t></m:r></m:oMath></a14:m></a:p>"#,
            r#"<a:p><a:r><a:t>Before </a:t></a:r><a14:m><m:oMathPara>"#,
            r#"<m:oMathParaPr><m:jc m:val="left"/></m:oMathParaPr>{}{}"#,
            r#"</m:oMathPara></a14:m></a:p>"#,
            r#"<a:p><a14:m><m:oMathPara><m:oMathParaPr><m:jc m:val="right"/></m:oMathParaPr>"#,
            r#"{}</m:oMathPara></a14:m></a:p>"#,
        ),
        pptx_radical('q'),
        pptx_radical('r'),
        pptx_radical('w'),
    );
    // The rest: the branches a page chooses between, an equation too wide for the line it stands on,
    // and one whose layout draws nothing at all.
    let carriers = concat!(
        r#"<a:p><mc:AlternateContent><mc:Choice Requires="a14"><a14:unknown/></mc:Choice>"#,
        r#"<mc:Choice Requires="p14"><a:r><a:t>later choice</a:t></a:r></mc:Choice>"#,
        r#"<mc:Fallback><a:r><a:t>plain fallback</a:t></a:r></mc:Fallback></mc:AlternateContent></a:p>"#,
        r#"<a:p><mc:AlternateContent><mc:Choice Requires="a14"><a:r><a:t>first branch</a:t></a:r></mc:Choice>"#,
        r#"<mc:Choice Requires="p14"><a:r><a:t>second branch</a:t></a:r></mc:Choice>"#,
        r#"<mc:Fallback><a:r><a:t>spare branch</a:t></a:r></mc:Fallback></mc:AlternateContent></a:p>"#,
        r#"<a:p><a14:m><m:oMath><m:r><m:t>j</m:t></m:r></m:oMath></a14:m><a:r><a:t> and </a:t></a:r>"#,
        r#"<a14:m><m:oMath><m:r><m:t>k</m:t></m:r></m:oMath></a14:m></a:p>"#,
        // An equation wider than the room the words before it leave, and narrower than the column:
        // it moves to a line of its own and fits there.
        r#"<a:p><a:r><a:t>A line already carrying words </a:t></a:r><a14:m><m:oMath><m:r>"#,
        r#"<m:t>an equation that cannot stand beside them</m:t></m:r></m:oMath></a14:m></a:p>"#,
        // A phantom is drawn as the space it takes and as nothing else: the deck counts the equation
        // as one it did not draw and gives it no line.
        r#"<a:p><a14:m><m:oMath><m:phant><m:e><m:r><m:t>hidden</m:t></m:r></m:e></m:phant></m:oMath></a14:m></a:p>"#,
    );
    let slide = |body: &str, table: &str| {
        format!(
            "{DECLARATION}<p:sld {PPTX_NAMESPACES} \
             xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" \
             xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
             <p:cSld><p:spTree>{PPTX_EMPTY_TREE}\
             <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Body\"/><p:cNvSpPr/><p:nvPr>\
             <p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/>\
             <a:lstStyle/>{body}</p:txBody></p:sp>{table}</p:spTree></p:cSld>\
             <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
        )
    };
    pptx_deck(
        &[
            PptxSlide::new(slide(&equations, "")),
            PptxSlide::new(slide(carriers, &table)),
        ],
        "",
        "",
        &[],
    )
}

/// One equation of a slide's display paragraph: a square root over the letter `character`.
fn pptx_radical(character: char) -> String {
    format!(
        "<m:oMath><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>\
         <m:e><m:r><m:t>{character}</m:t></m:r></m:e></m:rad></m:oMath>"
    )
}

/// A Word document carrying a styled table — its style, look flags, conditional shading, a direct
/// cell shading, a vertical merge, row height rules, a clipped row and a wave border — and a long
/// table whose heading row repeats across pages and whose unsplittable row is taller than a page.
#[must_use]
pub fn docx_tables_styled() -> Vec<u8> {
    const STYLES: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:docDefaults><w:rPrDefault/><w:pPrDefault/></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
        r#"<w:style w:type="table" w:styleId="BaseGrid"><w:name w:val="Base Grid"/>"#,
        r#"<w:tblPr><w:tblBorders>"#,
        r#"<w:top w:val="single" w:sz="4" w:color="808080"/>"#,
        r#"<w:left w:val="single" w:sz="4" w:color="808080"/>"#,
        r#"<w:bottom w:val="single" w:sz="4" w:color="808080"/>"#,
        r#"<w:right w:val="single" w:sz="4" w:color="808080"/>"#,
        r#"<w:insideH w:val="single" w:sz="4" w:color="BFBFBF"/>"#,
        r#"<w:insideV w:val="single" w:sz="4" w:color="BFBFBF"/>"#,
        r#"</w:tblBorders><w:tblCellMar>"#,
        r#"<w:top w:w="40" w:type="dxa"/><w:left w:w="108" w:type="dxa"/>"#,
        r#"<w:bottom w:w="40" w:type="dxa"/><w:right w:w="108" w:type="dxa"/>"#,
        r#"</w:tblCellMar></w:tblPr></w:style>"#,
        r#"<w:style w:type="table" w:styleId="FancyTable"><w:name w:val="Fancy Table"/>"#,
        r#"<w:basedOn w:val="BaseGrid"/><w:tblPr><w:jc w:val="center"/></w:tblPr>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:b/><w:color w:val="FFFFFF"/></w:rPr>"#,
        r#"<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="1F4E79"/>"#,
        r#"<w:tcBorders><w:bottom w:val="single" w:sz="12" w:color="1F4E79"/></w:tcBorders>"#,
        r#"</w:tcPr></w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="band1Horz"><w:tcPr>"#,
        r#"<w:shd w:val="clear" w:color="auto" w:fill="DEEAF6"/>"#,
        r#"</w:tcPr></w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="firstCol"><w:rPr><w:b/></w:rPr></w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="nwCell"><w:tcPr>"#,
        r#"<w:shd w:val="clear" w:color="auto" w:fill="BDD7EE"/>"#,
        r#"</w:tcPr></w:tblStylePr>"#,
        r#"</w:style>"#,
        r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/>"#,
        r#"<w:tblPr><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/>"#,
        r#"<w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/>"#,
        r#"</w:tblCellMar></w:tblPr></w:style></w:styles>"#,
    );
    let cell = |text: &str, properties: &str| {
        format!(
            "<w:tc><w:tcPr>{properties}</w:tcPr><w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p></w:tc>"
        )
    };
    let clipped = "This row states an exact height, so every line past its bottom edge is clipped and named on the page rather than drawn.";
    let styled = format!(
        concat!(
            r#"<w:p><w:r><w:t>Styled tables</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="FancyTable"/>"#,
            r#"<w:tblW w:type="pct" w:w="5000"/><w:jc w:val="center"/>"#,
            r#"<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/>"#,
            r#"</w:tblPr><w:tblGrid><w:gridCol w:w="3008"/><w:gridCol w:w="3008"/><w:gridCol w:w="3008"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:tblHeader/></w:trPr>{head_a}{head_b}{head_c}</w:tr>"#,
            r#"<w:tr>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/><w:vAlign w:val="center"/></w:tcPr><w:p><w:r><w:t>Merged down</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:bottom w:val="double" w:sz="6" w:color="C00000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Double below</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="FFF2CC"/><w:tcBorders><w:top w:val="wave" w:sz="8" w:color="2E74B5"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Wave top</w:t></w:r></w:p></w:tc>"#,
            r#"</w:tr>"#,
            r#"<w:tr>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:top w:val="dashed" w:sz="8" w:color="00B050"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Dashed above</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcBorders><w:top w:val="wave" w:sz="8" w:color="2E74B5"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Second row</w:t></w:r></w:p></w:tc>"#,
            r#"</w:tr>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="200" w:hRule="atLeast"/></w:trPr>"#,
            r#"<w:tc><w:p><w:r><w:t>A row stated at least as tall as its content grows to fit the wrapped lines its text needs</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>Grows</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>Tall</w:t></w:r></w:p></w:tc>"#,
            r#"</w:tr>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="exact"/></w:trPr>"#,
            r#"<w:tc><w:p><w:r><w:t>{clipped}</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcMar><w:left w:w="200" w:type="dxa"/></w:tcMar></w:tcPr><w:p><w:r><w:t>Cell margin</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:vAlign w:val="bottom"/></w:tcPr><w:p><w:r><w:t>Bottom aligned</w:t></w:r></w:p></w:tc>"#,
            r#"</w:tr></w:tbl>"#,
        ),
        clipped = clipped,
        head_a = cell("Head A", ""),
        head_b = cell("Head B", ""),
        head_c = cell("Head C", ""),
    );
    let mut rows = String::new();
    for index in 1..=45 {
        let first = if index == 1 {
            "<w:tc><w:tcPr><w:vMerge w:val=\"restart\"/></w:tcPr><w:p><w:r><w:t>Merged across pages</w:t></w:r></w:p></w:tc>".to_string()
        } else {
            "<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>".to_string()
        };
        let _ = write!(
            rows,
            concat!(
                "<w:tr>",
                "{first}",
                "<w:tc><w:p><w:r><w:t>{index}</w:t></w:r></w:p></w:tc>",
                "<w:tc><w:p><w:r><w:t>Value {index}</w:t></w:r></w:p></w:tc></w:tr>",
            ),
            first = first,
            index = index,
        );
    }
    let mut tall = String::new();
    for line in 1..=90 {
        let _ = write!(tall, "<w:p><w:r><w:t>Tall line {line}</w:t></w:r></w:p>");
    }
    let _ = write!(
        rows,
        "<w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:tcPr><w:gridSpan w:val=\"2\"/></w:tcPr>{tall}</w:tc></w:tr>"
    );
    let flowing = format!(
        concat!(
            r#"<w:p><w:r><w:t>Tables across pages</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblW w:type="pct" w:w="5000"/><w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:color="808080"/>"#,
            r#"<w:left w:val="single" w:sz="4" w:color="808080"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:color="808080"/>"#,
            r#"<w:right w:val="single" w:sz="4" w:color="808080"/>"#,
            r#"<w:insideH w:val="single" w:sz="4" w:color="BFBFBF"/>"#,
            r#"<w:insideV w:val="single" w:sz="4" w:color="BFBFBF"/>"#,
            r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="3008"/><w:gridCol w:w="3008"/><w:gridCol w:w="3008"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:p><w:r><w:t>Row</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>Number</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"{rows}</w:tbl>"#,
            r#"<w:p><w:r><w:t>A table naming a style the package does not carry</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="NoSuchStyle"/><w:tblW w:type="pct" w:w="5000"/>"#,
            r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:color="FF0000"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:color="FF0000"/></w:tblBorders></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="9024"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Missing style</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708"/></w:sectPr>"#,
        ),
        rows = rows,
    );
    let body = format!("{styled}{flowing}");
    let rels = docx_rels(&[("rId1", "styles", "styles.xml")]);
    let types = docx_content_types(&[], &[("/word/styles.xml", DOCX_STYLES_TYPE)]);
    docx_package_around(
        &body,
        &docx_rich_namespaces(),
        &rels,
        &types,
        &[("word/styles.xml", STYLES.as_bytes())],
    )
}

/// A deck whose one slide holds a table styled by a carried table style: a header row, banded
/// rows, a direct cell fill and anchor, a horizontal and a vertical merge, and a theme-coloured
/// dashed border.
#[must_use]
pub fn pptx_tables_styled() -> Vec<u8> {
    const STYLE: &str = "{7B5A9D1E-2C4F-4A61-9E3B-5D8C1F2A4B6E}";
    const TABLE_STYLES: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{7B5A9D1E-2C4F-4A61-9E3B-5D8C1F2A4B6E}">"#,
        r#"<a:tblStyle styleId="{7B5A9D1E-2C4F-4A61-9E3B-5D8C1F2A4B6E}" styleName="Deck Table Style">"#,
        r#"<a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef></a:tcTxStyle>"#,
        r#"<a:tcStyle><a:tcBdr>"#,
        r#"<a:left><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:prstDash val="dash"/></a:ln></a:left>"#,
        r#"<a:right><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:prstDash val="dash"/></a:ln></a:right>"#,
        r#"<a:top><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:top>"#,
        r#"<a:bottom><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:bottom>"#,
        r#"</a:tcBdr><a:fill><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>"#,
        r#"<a:band1Horz><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="D9E2F3"/></a:solidFill></a:fill></a:tcStyle></a:band1Horz>"#,
        r#"<a:firstRow><a:tcTxStyle b="1"><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></a:tcTxStyle>"#,
        r#"<a:tcStyle><a:tcBdr><a:bottom><a:ln w="25400"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:ln></a:bottom></a:tcBdr>"#,
        r#"<a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:firstRow>"#,
        r#"</a:tblStyle></a:tblStyleLst>"#,
    );
    let cell = |text: &str, attributes: &str, anchor: &str, fill: &str| {
        let run = if text.is_empty() {
            String::new()
        } else {
            format!("<a:r><a:rPr lang=\"en-US\" sz=\"1400\"/><a:t>{text}</a:t></a:r>")
        };
        let properties = if anchor.is_empty() && fill.is_empty() {
            "<a:tcPr/>".to_string()
        } else {
            format!("<a:tcPr{anchor}>{fill}</a:tcPr>")
        };
        format!(
            "<a:tc{attributes}><a:txBody><a:bodyPr/><a:lstStyle/><a:p>{run}<a:endParaRPr lang=\"en-US\" sz=\"1400\"/></a:p></a:txBody>{properties}</a:tc>"
        )
    };
    let header = format!(
        "<a:tr h=\"457200\">{}{}{}</a:tr>",
        cell("Item", "", "", ""),
        cell("Qty", "", "", ""),
        cell("Total", "", "", ""),
    );
    let second = format!(
        "<a:tr h=\"457200\">{}{}{}</a:tr>",
        cell("Merged across", " gridSpan=\"2\"", "", ""),
        cell("", " hMerge=\"1\"", "", ""),
        cell(
            "One",
            "",
            " anchor=\"b\"",
            "<a:solidFill><a:srgbClr val=\"FFC000\"/></a:solidFill>"
        ),
    );
    let third = format!(
        "<a:tr h=\"457200\">{}{}{}</a:tr>",
        cell("Merged down", " rowSpan=\"2\"", "", ""),
        cell(
            "Dashed",
            "",
            "",
            "<a:lnL w=\"19050\" cmpd=\"dbl\"><a:solidFill><a:schemeClr val=\"accent2\"/></a:solidFill><a:prstDash val=\"dash\"/></a:lnL>"
        ),
        cell(
            "Centred",
            "",
            " anchor=\"ctr\"",
            "<a:solidFill><a:srgbClr val=\"E2EFDA\"/></a:solidFill>"
        ),
    );
    let fourth = format!(
        "<a:tr h=\"457200\">{}{}{}</a:tr>",
        cell("", " vMerge=\"1\"", "", ""),
        cell("Plain", "", "", ""),
        cell("Plain two", "", "", ""),
    );
    let table = format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Table 4"/>"#,
            r#"<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="914400" y="914400"/><a:ext cx="7315200" cy="2743200"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">"#,
            r#"<a:tbl><a:tblPr firstRow="1" bandRow="1"><a:tableStyleId>{style}</a:tableStyleId></a:tblPr>"#,
            r#"<a:tblGrid><a:gridCol w="2438400"/><a:gridCol w="2438400"/><a:gridCol w="2438400"/></a:tblGrid>"#,
            r#"{header}{second}{third}{fourth}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        ),
        style = STYLE,
        header = header,
        second = second,
        third = third,
        fourth = fourth,
    );
    let slide = pptx_slide(&table);
    let presentation_extra = r#"<Relationship Id="rId20" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles" Target="tableStyles.xml"/>"#;
    let content_extra = r#"<Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/>"#;
    pptx_deck(
        &[PptxSlide::new(slide)],
        presentation_extra,
        content_extra,
        &[("ppt/tableStyles.xml", TABLE_STYLES.as_bytes())],
    )
}

/// A workbook whose one sheet carries a cell fill, borders of several forms, a wrapped cell, a
/// rotated cell, a number too wide for its column, overflow, clipping, a merged range, conditional
/// formats (data bar, colour scale, icon set, a rule this renderer does not draw and an icon set
/// whose glyph the carried face may lack) and a sparkline.
#[must_use]
pub fn xlsx_cell_paint() -> Vec<u8> {
    const STYLES: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts count="2"><font><sz val="11"/><name val="Calibri"/><family val="2"/><scheme val="minor"/></font>"#,
        r#"<font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/><family val="2"/><scheme val="minor"/></font></fonts>"#,
        r#"<fills count="6">"#,
        r#"<fill><patternFill patternType="none"/></fill>"#,
        r#"<fill><patternFill patternType="gray125"/></fill>"#,
        r#"<fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/><bgColor indexed="64"/></patternFill></fill>"#,
        r#"<fill><patternFill patternType="solid"><fgColor theme="4" tint="0.4"/><bgColor indexed="64"/></patternFill></fill>"#,
        r#"<fill><patternFill patternType="solid"><fgColor indexed="10"/><bgColor indexed="64"/></patternFill></fill>"#,
        r#"<fill><patternFill patternType="lightGrid"/></fill>"#,
        r#"</fills>"#,
        r#"<borders count="6">"#,
        r#"<border><left/><right/><top/><bottom/><diagonal/></border>"#,
        r#"<border><left style="thin"><color rgb="FF000000"/></left><right style="thin"><color rgb="FF000000"/></right>"#,
        r#"<top style="thin"><color rgb="FF000000"/></top><bottom style="thin"><color rgb="FF000000"/></bottom><diagonal/></border>"#,
        r#"<border><left/><right/><top/><bottom style="medium"><color rgb="FFFF0000"/></bottom><diagonal/></border>"#,
        r#"<border><left/><right/><top style="double"><color theme="4"/></top><bottom/><diagonal/></border>"#,
        r#"<border diagonalUp="1"><left/><right/><top/><bottom/><diagonal style="thin"><color rgb="FF00B050"/></diagonal></border>"#,
        r#"<border><left style="dashed"><color indexed="5"/></left><right/><top/><bottom/><diagonal/></border>"#,
        r#"</borders>"#,
        r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
        r#"<cellXfs count="14">"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="2" borderId="0" xfId="0" applyFill="1"><alignment vertical="center"/></xf>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"><alignment vertical="bottom"/></xf>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="2" xfId="0" applyBorder="1"><alignment vertical="top"/></xf>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="3" xfId="0" applyBorder="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="4" xfId="0" applyBorder="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="5" xfId="0" applyBorder="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="3" borderId="0" xfId="0" applyFill="1"><alignment wrapText="1" vertical="top"/></xf>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"><alignment textRotation="45"/></xf>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="4" borderId="0" xfId="0" applyFill="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="5" borderId="0" xfId="0" applyFill="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="3" borderId="0" xfId="0" applyFill="1"/>"#,
        r#"<xf numFmtId="1" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
        r#"</cellXfs>"#,
        r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>"#,
        r#"<dxfs count="1"><dxf><font><b/><color rgb="FF9C0006"/></font>"#,
        r#"<fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf></dxfs>"#,
        r#"<colors><indexedColors><rgbColor rgb="FF00FFFF"/><rgbColor rgb="FFFFFFFF"/>"#,
        r#"<rgbColor rgb="FFFF0000"/><rgbColor rgb="FF00FF00"/><rgbColor rgb="FF0000FF"/>"#,
        r#"<rgbColor rgb="FFFFFF00"/><rgbColor rgb="FFFF00FF"/><rgbColor rgb="FF00FFFF"/>"#,
        r#"<rgbColor rgb="FF000000"/><rgbColor rgb="FFFFFFFF"/><rgbColor rgb="FF00FFFF"/>"#,
        r#"</indexedColors></colors>"#,
        r#"</styleSheet>"#,
    );
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" "#,
        r#"xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#,
        r#"<sheetFormatPr defaultRowHeight="15"/>"#,
        r#"<cols>"#,
        r#"<col min="1" max="7" width="12" customWidth="1"/>"#,
        r#"<col min="8" max="8" width="6" customWidth="1"/>"#,
        r#"<col min="9" max="9" width="12" customWidth="1"/>"#,
        r#"</cols><sheetData>"#,
        r#"<row r="1" ht="20" customHeight="1">"#,
        r#"<c r="A1" t="inlineStr"><is><t>Paint</t></is></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>Bar</t></is></c>"#,
        r#"<c r="C1" t="inlineStr"><is><t>Scale</t></is></c>"#,
        r#"<c r="D1" t="inlineStr"><is><t>Icon</t></is></c>"#,
        r#"<c r="E1" t="inlineStr"><is><t>Wrap</t></is></c>"#,
        r#"<c r="F1" t="inlineStr"><is><t>Spark</t></is></c>"#,
        r#"<c r="G1" t="inlineStr"><is><t>Overflow</t></is></c>"#,
        r#"<c r="H1" t="inlineStr"><is><t>Hashes</t></is></c>"#,
        r#"<c r="I1" t="inlineStr"><is><t>Rotated</t></is></c>"#,
        r#"</row>"#,
        r#"<row r="2">"#,
        r#"<c r="A2" s="1" t="inlineStr"><is><t>Filled</t></is></c>"#,
        r#"<c r="B2"><v>10</v></c><c r="C2"><v>5</v></c><c r="D2"><v>10</v></c>"#,
        r#"<c r="E2" s="8" t="inlineStr"><is><t>Alpha beta gamma</t></is></c>"#,
        r#"<c r="F2"/>"#,
        r#"<c r="G2" t="inlineStr"><is><t>Overflowing text</t></is></c>"#,
        r#"<c r="H2" s="13"><v>123456789012345</v></c>"#,
        r#"<c r="I2" s="9" t="inlineStr"><is><t>Rot</t></is></c>"#,
        r#"</row>"#,
        r#"<row r="3">"#,
        r#"<c r="A3" t="inlineStr"><is><t>Row three</t></is></c>"#,
        r#"<c r="B3"><v>30</v></c><c r="C3"><v>15</v></c><c r="D3"><v>50</v></c>"#,
        r#"<c r="E3" s="8" t="inlineStr"><is><t>Delta epsilon zeta</t></is></c>"#,
        r#"<c r="F3"/>"#,
        r#"<c r="G3" t="inlineStr"><is><t>Overflowing text</t></is></c>"#,
        r#"<c r="H3"/><c r="I3"/>"#,
        r#"</row>"#,
        r#"<row r="4" ht="18" customHeight="1">"#,
        r#"<c r="A4" s="3" t="inlineStr"><is><t>Bordered</t></is></c>"#,
        r#"<c r="B4"><v>60</v></c><c r="C4"><v>25</v></c><c r="D4"><v>90</v></c>"#,
        r#"<c r="E4" t="inlineStr"><is><t>Clip me at the edge of the cell</t></is></c>"#,
        r#"<c r="F4"/><c r="G4"/><c r="H4"/><c r="I4"/>"#,
        r#"</row>"#,
        r#"<row r="5" ht="22" customHeight="1">"#,
        r#"<c r="A5" s="6" t="inlineStr"><is><t>Diagonal</t></is></c>"#,
        r#"<c r="B5" s="7" t="inlineStr"><is><t>Dashed</t></is></c>"#,
        r#"<c r="C5" s="10" t="inlineStr"><is><t>Indexed</t></is></c>"#,
        r#"<c r="D5" s="11" t="inlineStr"><is><t>Pattern</t></is></c>"#,
        r#"<c r="E5" s="5" t="inlineStr"><is><t>Double top</t></is></c>"#,
        r#"<c r="F5" s="4" t="inlineStr"><is><t>Medium bottom</t></is></c>"#,
        r#"<c r="G5" s="12" t="inlineStr"><is><t>Theme fill</t></is></c>"#,
        r#"<c r="H5"/><c r="I5"/>"#,
        r#"</row>"#,
        r#"<row r="6" ht="18" customHeight="1">"#,
        r#"<c r="A6" s="1" t="inlineStr"><is><t>Merged</t></is></c>"#,
        r#"<c r="B6"/><c r="C6"/><c r="D6"/>"#,
        r#"</row>"#,
        r#"<row r="7" ht="18" customHeight="1"><c r="A7"/><c r="B7"/></row>"#,
        r#"<row r="8" ht="18" customHeight="1"><c r="A8" t="inlineStr"><is><t>Rule below</t></is></c></row>"#,
        r#"<row r="9" ht="18" customHeight="1"/>"#,
        r#"<row r="10" ht="18" customHeight="1"><c r="A10"><v>50</v></c></row>"#,
        r#"<row r="12" ht="18" customHeight="1"><c r="A12"><f>SUM(B2:B4)</f><v>100</v></c><c r="B12" t="inlineStr"><is><t>Total</t></is></c></row>"#,
        r#"</sheetData>"#,
        r#"<mergeCells count="1"><mergeCell ref="A6:B7"/></mergeCells>"#,
        r#"<conditionalFormatting sqref="B2:B4"><cfRule type="dataBar" priority="1">"#,
        r#"<dataBar><cfvo type="min"/><cfvo type="max"/><color rgb="FF638EC6"/></dataBar>"#,
        r#"</cfRule></conditionalFormatting>"#,
        r#"<conditionalFormatting sqref="C2:C4"><cfRule type="colorScale" priority="2">"#,
        r#"<colorScale><cfvo type="min"/><cfvo type="percentile" val="50"/><cfvo type="max"/>"#,
        r#"<color rgb="FFF8696B"/><color rgb="FFFFEB84"/><color rgb="FF63BE7B"/></colorScale>"#,
        r#"</cfRule></conditionalFormatting>"#,
        r#"<conditionalFormatting sqref="D2:D4"><cfRule type="iconSet" priority="3">"#,
        r#"<iconSet iconSet="3Arrows"><cfvo type="percent" val="0"/><cfvo type="percent" val="33"/>"#,
        r#"<cfvo type="percent" val="67"/></iconSet></cfRule></conditionalFormatting>"#,
        r#"<conditionalFormatting sqref="D5:D5"><cfRule type="iconSet" priority="4">"#,
        r#"<iconSet iconSet="3Flags"><cfvo type="percent" val="0"/><cfvo type="percent" val="33"/>"#,
        r#"<cfvo type="percent" val="67"/></iconSet></cfRule></conditionalFormatting>"#,
        r#"<conditionalFormatting sqref="A9:A9"><cfRule type="cellIs" operator="greaterThan" priority="5" dxfId="0">"#,
        r#"<formula>0</formula></cfRule></conditionalFormatting>"#,
        r#"<conditionalFormatting sqref="A10:A10"><cfRule type="iconSet" priority="6">"#,
        r#"<iconSet iconSet="5Boxes"><cfvo type="percent" val="0"/><cfvo type="percent" val="20"/>"#,
        r#"<cfvo type="percent" val="40"/><cfvo type="percent" val="60"/><cfvo type="percent" val="80"/>"#,
        r#"</iconSet></cfRule></conditionalFormatting>"#,
        r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>"#,
        r#"<pageSetup paperSize="1" orientation="portrait"/>"#,
        r#"<extLst><ext uri="{05C60535-1F16-4fd2-B633-F4F36F0B64E0}">"#,
        r#"<x14:sparklineGroups><x14:sparklineGroup displayEmptyCellsAs="gap" minAxisType="min" maxAxisType="max">"#,
        r#"<x14:colorSeries rgb="FF4472C4"/>"#,
        r#"<x14:sparklines>"#,
        r#"<x14:sparkline><xm:f>Paint!B2:B4</xm:f><xm:sqref>F2</xm:sqref></x14:sparkline>"#,
        r#"<x14:sparkline><xm:f>Paint!C2:C4</xm:f><xm:sqref>F3</xm:sqref></x14:sparkline>"#,
        r#"<x14:sparkline><xm:f>Paint!D2:D4</xm:f><xm:sqref>F4</xm:sqref></x14:sparkline>"#,
        r#"<x14:sparkline><xm:f>Paint!Z1:Z3</xm:f><xm:sqref>F5</xm:sqref></x14:sparkline>"#,
        r#"</x14:sparklines></x14:sparklineGroup></x14:sparklineGroups>"#,
        r#"</ext></extLst>"#,
        r#"</worksheet>"#,
    );
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Paint" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
        ("rId3", "theme", "theme/theme1.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        (
            "/xl/theme/theme1.xml",
            "application/vnd.openxmlformats-officedocument.theme+xml",
        ),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", STYLES.as_bytes()),
            ("xl/theme/theme1.xml", PPTX_THEME.as_bytes()),
        ],
    )
}

/// A deck with a real master and layout, a background stated by a theme reference, shapes on both
/// the master and the layout, and a slide-number placeholder on the slide.
#[must_use]
pub fn pptx_master_background() -> Vec<u8> {
    let bar = |id: u32, name: &str, colour: &str, y: i64| {
        format!(
            concat!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
                r#"<p:spPr><a:xfrm><a:off x="457200" y="{y}"/><a:ext cx="2286000" cy="274320"/></a:xfrm>"#,
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{colour}"/></a:solidFill>"#,
                r#"<a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>"#,
                r#"<a:p><a:r><a:rPr lang="en-US" sz="1200"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr>"#,
                r#"<a:t>{name}</a:t></a:r></a:p></p:txBody></p:sp>"#,
            ),
            id = id,
            name = name,
            colour = colour,
            y = y,
        )
    };
    let slide_number = concat!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="20" name="Slide Number"/>"#,
        r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldNum" sz="quarter" idx="10"/></p:nvPr></p:nvSpPr>"#,
        r#"<p:spPr><a:xfrm><a:off x="8000000" y="4700000"/><a:ext cx="900000" cy="400000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>"#,
        r#"<a:p><a:fld id="{11111111-1111-1111-1111-111111111111}" type="slidenum"><a:rPr lang="en-US"/><a:t>99</a:t></a:fld></a:p></p:txBody></p:sp>"#,
    );
    let master = PPTX_LAYOUT_DECK_MASTER
        .replace(
            "</p:spTree>",
            &format!("{}</p:spTree>", bar(30, "Master bar", "0000FF", 3_000_000)),
        )
        .replace(
            "<p:txStyles>",
            r#"<p:hf sldNum="1" hdr="0" ftr="1" dt="1"/><p:txStyles>"#,
        );
    let layout = PPTX_LAYOUT_DECK_TITLE_AND_CONTENT
        .replace(
            r#"<p:cSld name="Title and Content"><p:spTree>"#,
            concat!(
                r#"<p:cSld name="Title and Content">"#,
                r#"<p:bg><p:bgRef idx="1001"><a:schemeClr val="accent1"/></p:bgRef></p:bg>"#,
                r#"<p:spTree>"#,
            ),
        )
        .replace(
            "</p:spTree>",
            &format!("{}</p:spTree>", bar(31, "Layout bar", "FF0000", 4_000_000)),
        );
    let slide =
        PPTX_LAYOUT_DECK_SLIDE.replace("</p:spTree>", &format!("{slide_number}</p:spTree>"));
    pptx_layout_deck_parts(
        PPTX_LAYOUT_DECK_PRESENTATION.as_bytes(),
        master.as_bytes(),
        layout.as_bytes(),
        slide.as_bytes(),
    )
}

/// A Word document whose page carries a background it displays and a header taller than the top
/// margin, so the body starts below the header's own bottom.
#[must_use]
pub fn docx_background_tall_header() -> Vec<u8> {
    docx_with_background(true, true)
}

/// The same document with the background carried but not displayed.
#[must_use]
pub fn docx_background_hidden() -> Vec<u8> {
    docx_with_background(false, false)
}

fn docx_with_background(display: bool, tall_header: bool) -> Vec<u8> {
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
        r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
        r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#,
        r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#,
        r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
        r#"</Types>"#,
    );
    let root_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
        r#"</Relationships>"#,
    );
    let document = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<w:background w:color="FFF2CC"/><w:body>"#,
        r#"<w:p><w:r><w:t>Alpha paragraph one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Beta paragraph two</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Gamma paragraph three</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId2"/>"#,
        r#"<w:footerReference w:type="default" r:id="rId3"/>"#,
        r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" w:header="709" w:footer="709" w:gutter="0"/>"#,
        r#"</w:sectPr></w:body></w:document>"#,
    );
    let document_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
        r#"</Relationships>"#,
    );
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:styleId="Normal" w:default="1"><w:name w:val="Normal"/></w:style>"#,
        r#"</w:styles>"#,
    );
    let header_lines: String = (1..=if tall_header { 4 } else { 1 })
        .map(|line| {
            format!(
                r#"<w:p><w:r><w:t>{}</w:t></w:r></w:p>"#,
                if tall_header {
                    format!("Tall header line {line}")
                } else {
                    "Header text".to_string()
                }
            )
        })
        .collect();
    let header = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{header_lines}</w:hdr>"#
    );
    let footer = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:p><w:r><w:t>Footer text</w:t></w:r></w:p></w:ftr>"#,
    );
    let settings = if display {
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:displayBackgroundShape/></w:settings>"#
    } else {
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#
    };
    let parts: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", document_rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/header1.xml", header.as_bytes()),
        ("word/footer1.xml", footer.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
    ];
    package(&parts)
}

/// A workbook whose sheet states a print area and a printed header and footer.
#[must_use]
pub fn xlsx_print_area_header() -> Vec<u8> {
    let mut strings: Vec<String> = Vec::new();
    let mut intern = |text: &str| -> usize {
        if let Some(index) = strings.iter().position(|string| string == text) {
            return index;
        }
        strings.push(text.to_string());
        strings.len() - 1
    };
    let mut rows = String::new();
    for row in 1..=12 {
        let item = intern(&format!("Item {row}"));
        let note = intern(&format!("Note {row}"));
        let outside = intern("Outside");
        let b = if row == 6 {
            r#"<c r="B6"><f>SUM(B2:B5)</f><v>14</v></c>"#.to_string()
        } else {
            format!(r#"<c r="B{row}"><v>{row}</v></c>"#)
        };
        rows.push_str(&format!(
            r#"<row r="{row}" ht="15" customHeight="1"><c r="A{row}" t="s"><v>{item}</v></c>{b}<c r="C{row}" t="s"><v>{note}</v></c><c r="D{row}" t="s"><v>{outside}</v></c></row>"#
        ));
    }
    let mut shared = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{}" uniqueCount="{}">"#,
        strings.len(),
        strings.len(),
    );
    for text in &strings {
        shared.push_str(&format!(r#"<si><t>{text}</t></si>"#));
    }
    shared.push_str("</sst>");
    let sheet = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<cols><col min="1" max="1" width="14" customWidth="1"/><col min="2" max="2" width="10" customWidth="1"/><col min="3" max="3" width="14" customWidth="1"/><col min="4" max="4" width="12" customWidth="1"/></cols>"#,
            r#"<sheetData>{rows}</sheetData>"#,
            r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>"#,
            r#"<pageSetup paperSize="9"/>"#,
            r#"<headerFooter><oddHeader>&amp;LPrinted report&amp;R&amp;A page &amp;P of &amp;N</oddHeader>"#,
            r#"<oddFooter>&amp;CFooter &amp;P/&amp;N</oddFooter></headerFooter>"#,
            r#"</worksheet>"#,
        ),
        rows = rows,
    );
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Print" sheetId="1" r:id="rId1"/></sheets>"#,
        r#"<definedNames><definedName name="_xlnm.Print_Area" localSheetId="0">Print!$A$1:$C$6</definedName></definedNames>"#,
        r#"</workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
        ("rId3", "sharedStrings", "sharedStrings.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
        (
            "/xl/sharedStrings.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml",
        ),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_STYLES.as_bytes()),
            ("xl/sharedStrings.xml", shared.as_bytes()),
        ],
    )
}

/// A workbook whose print setup exercises the options the renderer names rather than honours: a
/// draft hint, unhonoured page-setup options, a print area past the sheet's grid, header codes it
/// cannot draw, does not know, or needs a moment for, a `&K` colour argument and an unmarked footer
/// section, which the format centres.
#[must_use]
pub fn xlsx_print_options() -> Vec<u8> {
    let sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1" ht="15" customHeight="1"><c r="A1" t="inlineStr"><is><t>Draft sheet</t></is></c></row></sheetData>"#,
        r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>"#,
        r#"<pageSetup paperSize="9" draft="1" cellComments="atEnd" errors="dash" copies="2"/>"#,
        r#"<headerFooter><oddHeader>&amp;LPicture &amp;G&amp;KFF0000Red&amp;CStrike &amp;S&amp;RUnknown &amp;Z</oddHeader>"#,
        r#"<oddFooter>Date &amp;D</oddFooter></headerFooter>"#,
        r#"</worksheet>"#,
    );
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Options" sheetId="1" r:id="rId1"/></sheets>"#,
        r#"<definedNames><definedName name="_xlnm.Print_Area" localSheetId="0">Options!$A$1:$C$100</definedName></definedNames>"#,
        r#"</workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ],
    )
}

// ── chart, diagram, object, model, ink and media record fixtures ───────────────────────────────

/// The namespaces of a Word body that draws a chart or another DrawingML frame, including the
/// chart and markup-compatibility ones.
const DOCX_GRAPHIC_NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" "#,
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
    r#"xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:am3d="http://schemas.microsoft.com/office/drawing/2017/model3d" "#,
    r#"xmlns:aink="http://schemas.microsoft.com/office/drawing/2016/ink" "#,
    r#"xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main""#,
);

/// One inline Word drawing paragraph with the stated `extent` (EMU) around the stated `graphic`
/// markup, with `dist` zero on every side.
fn docx_inline_graphic(extent: (u32, u32), graphic: (&str, &str)) -> String {
    format!(
        concat!(
            r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">"#,
            r#"<wp:extent cx="{}" cy="{}"/><wp:docPr id="1" name="Graphic"/>"#,
            r#"<a:graphic><a:graphicData uri="{}">{}</a:graphicData></a:graphic>"#,
            r#"</wp:inline></w:drawing></w:r></w:p>"#,
        ),
        extent.0, extent.1, graphic.0, graphic.1,
    )
}

/// A classic column chart part for the recorded comparison: a title, a right legend, a category axis title, a
/// value axis with scaling and major gridlines, two named series with stated colours and data
/// labels.
fn chart_record_part() -> Vec<u8> {
    let series = |name: &str, colour: &str, values: &[&str]| {
        let mut vals = String::new();
        for (index, value) in values.iter().enumerate() {
            vals.push_str(&format!(r#"<c:pt idx="{index}"><c:v>{value}</c:v></c:pt>"#));
        }
        format!(
            concat!(
                "<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>",
                "<c:tx><c:strRef><c:f>Data!$B$1</c:f><c:strCache><c:ptCount val=\"1\"/>",
                "<c:pt idx=\"0\"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>",
                "<c:spPr><a:solidFill><a:srgbClr val=\"{colour}\"/></a:solidFill></c:spPr>",
                "<c:cat><c:strRef><c:f>Data!$A$2:$A$4</c:f><c:strCache><c:ptCount val=\"3\"/>",
                "<c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt>",
                "<c:pt idx=\"2\"><c:v>Mar</c:v></c:pt></c:strCache></c:strRef></c:cat>",
                "<c:val><c:numRef><c:f>Data!$B$2:$B$4</c:f><c:numCache>",
                "<c:formatCode>General</c:formatCode><c:ptCount val=\"3\"/>{vals}",
                "</c:numCache></c:numRef></c:val>",
                "<c:trendline><c:trendlineType val=\"linear\"/></c:trendline></c:ser>",
            ),
            name = name,
            colour = colour,
            vals = vals,
        )
    };
    let part = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart>"#,
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r>",
            r#"<a:rPr lang="en-US" sz="1400" b="1"/><a:t>Quarterly sales</a:t></a:r></a:p>"#,
            "</c:rich></c:tx><c:overlay val=\"0\"/></c:title>",
            "<c:autoTitleDeleted val=\"0\"/><c:plotArea><c:layout/>",
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>",
            "<c:varyColors val=\"0\"/>{first}{second}",
            "<c:dLbls><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/>",
            "<c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/>",
            "</c:dLbls><c:gapWidth val=\"150\"/><c:axId val=\"111\"/><c:axId val=\"222\"/>",
            "</c:barChart>",
            "<c:catAx><c:axId val=\"111\"/><c:scaling><c:orientation val=\"minMax\"/>",
            "</c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/>",
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r>",
            r#"<a:rPr lang="en-US" sz="1000"/><a:t>Month</a:t></a:r></a:p></c:rich></c:tx>"#,
            "</c:title><c:crossAx val=\"222\"/><c:crosses val=\"autoZero\"/>",
            "<c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/>",
            "<c:noMultiLvlLbl val=\"0\"/></c:catAx>",
            "<c:valAx><c:axId val=\"222\"/><c:scaling><c:orientation val=\"minMax\"/>",
            "<c:max val=\"40\"/><c:min val=\"0\"/></c:scaling><c:delete val=\"0\"/>",
            "<c:axPos val=\"l\"/><c:majorGridlines><c:spPr><a:ln w=\"6350\">",
            "<a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr>",
            "</c:majorGridlines>",
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r>",
            r#"<a:rPr lang="en-US" sz="1000"/><a:t>USD</a:t></a:r></a:p></c:rich></c:tx>"#,
            "</c:title><c:crossAx val=\"111\"/><c:crosses val=\"autoZero\"/>",
            "<c:crossBetween val=\"between\"/><c:majorUnit val=\"10\"/></c:valAx>",
            "</c:plotArea><c:legend><c:legendPos val=\"r\"/><c:overlay val=\"0\"/></c:legend>",
            "<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>",
        ),
        first = series("Revenue", "4472C4", &["10", "20", "30"]),
        second = series("Cost", "ED7D31", &["8", "12", "16"]),
    );
    part.into_bytes()
}

/// The one-inch margin every Word chart record document states, in twips.
const DOCX_CHART_MARGIN_TWIPS: u32 = 1440;
/// The inline chart extent every Word chart record document states, in EMU.
const DOCX_CHART_RECORD_EXTENT_EMU: (u32, u32) = (3_810_000, 2_540_000);

/// The section every Word chart record document states: A4 with the one-inch margins the engine's
/// default page states.
fn docx_chart_section() -> String {
    format!(
        concat!(
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
            r#"<w:pgMar w:top="{margin}" w:right="{margin}" w:bottom="{margin}" w:left="{margin}" "#,
            r#"w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#,
        ),
        margin = DOCX_CHART_MARGIN_TWIPS,
    )
}

/// The frame the Word chart record document gives its inline chart, in points from the page's
/// top-left corner.
pub fn docx_chart_record_frame() -> (f64, f64, f64, f64) {
    let margin = f64::from(DOCX_CHART_MARGIN_TWIPS) / 20.0;
    (
        margin,
        margin,
        f64::from(DOCX_CHART_RECORD_EXTENT_EMU.0) / 12_700.0,
        f64::from(DOCX_CHART_RECORD_EXTENT_EMU.1) / 12_700.0,
    )
}

/// The styles part the Word chart records share: Calibri at 11 points as the document default.
fn docx_chart_styles() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:docDefaults><w:rPrDefault><w:rPr>"#,
        r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/>"#,
        r#"<w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults></w:styles>"#,
    )
    .to_string()
}

/// A Word document whose body is one inline chart (300 by 200 points at the top-left margin)
/// followed by a paragraph.
#[must_use]
#[expect(
    clippy::format_in_format_args,
    reason = "the inline frame and the paragraph after it are built as their own pieces"
)]
pub fn docx_chart_record() -> Vec<u8> {
    let body = format!(
        "{}{}",
        format!(
            "{}{}",
            docx_inline_graphic(
                DOCX_CHART_RECORD_EXTENT_EMU,
                (
                    "http://schemas.openxmlformats.org/drawingml/2006/chart",
                    r#"<c:chart r:id="rId6"/>"#,
                ),
            ),
            r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr><w:t>After the chart</w:t></w:r></w:p>"#,
        ),
        docx_chart_section()
    );
    let rels = docx_rels(&[
        ("rId6", "chart", "charts/chart1.xml"),
        ("rId1", "styles", "styles.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/charts/chart1.xml", DOCX_CHART_TYPE),
            ("/word/styles.xml", DOCX_STYLES_TYPE),
        ],
    );
    let styles = docx_chart_styles();
    let chart = chart_record_part();
    docx_package_around(
        &body,
        DOCX_GRAPHIC_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/charts/chart1.xml", &chart),
            ("word/styles.xml", styles.as_bytes()),
        ],
    )
}

/// A Word document whose inline chart's values live only in an attached workbook: every series
/// carries a reference and no cached point.
#[must_use]
pub fn docx_chart_workbook_record() -> Vec<u8> {
    let body = format!(
        "{}{}",
        docx_inline_graphic(
            DOCX_CHART_RECORD_EXTENT_EMU,
            (
                "http://schemas.openxmlformats.org/drawingml/2006/chart",
                r#"<c:chart r:id="rId6"/>"#,
            ),
        ),
        docx_chart_section()
    );
    let chart = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<c:externalData r:id="rId1"/><c:chart><c:plotArea><c:barChart>"#,
        r#"<c:barDir val="col"/><c:grouping val="clustered"/>"#,
        r#"<c:ser><c:idx val="0"/><c:order val="0"/>"#,
        r#"<c:tx><c:strRef><c:f>Data!$B$1</c:f></c:strRef></c:tx>"#,
        r#"<c:cat><c:strRef><c:f>Data!$A$2:$A$4</c:f></c:strRef></c:cat>"#,
        r#"<c:val><c:numRef><c:f>Data!$B$2:$B$4</c:f></c:numRef></c:val></c:ser>"#,
        r#"<c:axId val="111"/><c:axId val="222"/></c:barChart>"#,
        r#"<c:catAx><c:axId val="111"/><c:crossAx val="222"/></c:catAx>"#,
        r#"<c:valAx><c:axId val="222"/><c:crossAx val="111"/></c:valAx>"#,
        r#"</c:plotArea></c:chart></c:chartSpace>"#,
    );
    let chart_rels = docx_rels(&[(
        "rId1",
        "package",
        "../embeddings/Microsoft_Excel_Worksheet1.xlsx",
    )]);
    let embedded = xlsx_rich();
    let rels = docx_rels(&[
        ("rId6", "chart", "charts/chart1.xml"),
        ("rId1", "styles", "styles.xml"),
    ]);
    let types = docx_content_types(
        &[(
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )],
        &[
            ("/word/charts/chart1.xml", DOCX_CHART_TYPE),
            ("/word/styles.xml", DOCX_STYLES_TYPE),
        ],
    );
    let styles = docx_chart_styles();
    docx_package_around(
        &body,
        DOCX_GRAPHIC_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/charts/chart1.xml", chart.as_bytes()),
            ("word/charts/_rels/chart1.xml.rels", chart_rels.as_bytes()),
            ("word/embeddings/Microsoft_Excel_Worksheet1.xlsx", &embedded),
            ("word/styles.xml", styles.as_bytes()),
        ],
    )
}

/// A Word document whose inline chart part cannot be read: the part is not a chart space.
#[must_use]
#[expect(
    clippy::format_in_format_args,
    reason = "the inline frame and the paragraph after it are built as their own pieces"
)]
pub fn docx_chart_unreadable_record() -> Vec<u8> {
    let body = format!(
        "{}{}",
        format!(
            "{}{}",
            docx_inline_graphic(
                DOCX_CHART_RECORD_EXTENT_EMU,
                (
                    "http://schemas.openxmlformats.org/drawingml/2006/chart",
                    r#"<c:chart r:id="rId6"/>"#,
                ),
            ),
            r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr><w:t>Unreadable chart</w:t></w:r></w:p>"#,
        ),
        docx_chart_section()
    );
    let rels = docx_rels(&[
        ("rId6", "chart", "charts/chart1.xml"),
        ("rId1", "styles", "styles.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            ("/word/charts/chart1.xml", DOCX_CHART_TYPE),
            ("/word/styles.xml", DOCX_STYLES_TYPE),
        ],
    );
    let styles = docx_chart_styles();
    docx_package_around(
        &body,
        DOCX_GRAPHIC_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/charts/chart1.xml", b"<chart/>"),
            ("word/styles.xml", styles.as_bytes()),
        ],
    )
}

/// A Word document whose inline chart is an extended `chartEx` part.
#[must_use]
#[expect(
    clippy::format_in_format_args,
    reason = "the inline frame and the paragraph after it are built as their own pieces"
)]
pub fn docx_chart_extended_record() -> Vec<u8> {
    let body = format!(
        "{}{}",
        format!(
            "{}{}",
            docx_inline_graphic(
                DOCX_CHART_RECORD_EXTENT_EMU,
                (
                    "http://schemas.microsoft.com/office/drawing/2014/chartex",
                    r#"<cx:chart r:id="rId6"/>"#,
                ),
            ),
            r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr><w:t>Extended chart</w:t></w:r></w:p>"#,
        ),
        docx_chart_section()
    );
    let rels = docx_rels(&[
        (
            "rId6",
            "http://schemas.microsoft.com/office/2014/relationships/chartEx",
            "charts/chartEx1.xml",
        ),
        ("rId1", "styles", "styles.xml"),
    ]);
    let types = docx_content_types(
        &[],
        &[
            (
                "/word/charts/chartEx1.xml",
                "application/vnd.ms-office.chartex+xml",
            ),
            ("/word/styles.xml", DOCX_STYLES_TYPE),
        ],
    );
    let styles = docx_chart_styles();
    let chart = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex">"#,
        r#"<cx:chartData><cx:data id="0"><cx:strDim type="cat"><cx:f>Data!$A$2:$A$4</cx:f>"#,
        r#"</cx:strDim><cx:numDim type="val"><cx:f>Data!$B$2:$B$4</cx:f></cx:numDim></cx:data>"#,
        r#"</cx:chartData></cx:chartSpace>"#,
    );
    docx_package_around(
        &body,
        DOCX_GRAPHIC_NAMESPACES,
        &rels,
        &types,
        &[
            ("word/charts/chartEx1.xml", chart.as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
        ],
    )
}

const XLSX_CHART_SHEET_MARGIN_IN: &str = "0.5";
const XLSX_CHART_SHEET_PAPER_SIZE: &str = "9";
const XLSX_CHART_SHEET_ORIENTATION: &str = "landscape";

/// The frame the chart-sheet record document gives its chart, in points from the page's top-left
/// corner: the stated paper less the stated margins.
pub fn xlsx_chart_sheet_record_frame() -> (f64, f64, f64, f64) {
    let page = &crate::vocabulary::vocabulary().page;
    let margin = XLSX_CHART_SHEET_MARGIN_IN
        .parse::<f64>()
        .expect("the fixture states a numeric margin")
        * 72.0;
    let (width, height) = if XLSX_CHART_SHEET_ORIENTATION == "landscape" {
        (page.height_pt, page.width_pt)
    } else {
        (page.width_pt, page.height_pt)
    };
    (margin, margin, width - 2.0 * margin, height - 2.0 * margin)
}

/// A workbook with one data sheet and one chart sheet: the chart sheet states A4 landscape with
/// half-inch margins and draws a classic column chart over its printable area.
#[must_use]
pub fn xlsx_chart_sheet_record() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Chart1" sheetId="2" r:id="rId2"/></sheets></workbook>"#,
    );
    let workbook_rels = xlsx_rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "chartsheet", "chartsheets/sheet1.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let content_types = xlsx_content_types(&[
        ("/xl/worksheets/sheet1.xml", XLSX_WORKSHEET_TYPE),
        ("/xl/chartsheets/sheet1.xml", XLSX_CHARTSHEET_TYPE),
        ("/xl/drawings/drawing1.xml", XLSX_DRAWING_TYPE),
        ("/xl/charts/chart1.xml", XLSX_CHART_TYPE),
        ("/xl/styles.xml", XLSX_STYLES_TYPE),
    ]);
    let data = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Month</t></is></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>Revenue</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>Jan</t></is></c><c r="B2"><v>10</v></c></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><is><t>Feb</t></is></c><c r="B3"><v>20</v></c></row>"#,
        r#"<row r="4"><c r="A4" t="inlineStr"><is><t>Mar</t></is></c><c r="B4"><v>30</v></c></row>"#,
        r#"<row r="5"><c r="A5" t="inlineStr"><is><t>Total</t></is></c>"#,
        r#"<c r="B5"><f>SUM(B2:B4)</f><v>60</v></c></row>"#,
        r#"</sheetData>"#,
        r#"<pageMargins left="0.5" right="0.5" top="0.5" bottom="0.5" header="0.3" footer="0.3"/>"#,
        r#"<pageSetup paperSize="9" orientation="portrait"/></worksheet>"#,
    );
    let chartsheet = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<chartsheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<sheetPr/><sheetViews><sheetView workbookViewId="0"/></sheetViews>"#,
            r#"<pageMargins left="{margin}" right="{margin}" top="{margin}" bottom="{margin}" header="0.3" footer="0.3"/>"#,
            r#"<pageSetup paperSize="{paper}" orientation="{orientation}"/>"#,
            r#"<drawing r:id="rId1"/></chartsheet>"#,
        ),
        margin = XLSX_CHART_SHEET_MARGIN_IN,
        paper = XLSX_CHART_SHEET_PAPER_SIZE,
        orientation = XLSX_CHART_SHEET_ORIENTATION,
    );
    let chartsheet_rels = xlsx_rels(&[("rId1", "drawing", "../drawings/drawing1.xml")]);
    let drawing = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="3600000" cy="2400000"/>"#,
        r#"<xdr:graphicFrame><xdr:nvGraphicFramePr>"#,
        r#"<xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>"#,
        r#"<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="3600000" cy="2400000"/></xdr:xfrm>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
        r#"<c:chart r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame>"#,
        r#"<xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"#,
    );
    let drawing_rels = xlsx_rels(&[("rId1", "chart", "../charts/chart1.xml")]);
    let chart = chart_record_part();
    xlsx_package_around(
        workbook,
        &workbook_rels,
        &content_types,
        &[
            ("xl/worksheets/sheet1.xml", data.as_bytes()),
            ("xl/chartsheets/sheet1.xml", chartsheet.as_bytes()),
            (
                "xl/chartsheets/_rels/sheet1.xml.rels",
                chartsheet_rels.as_bytes(),
            ),
            ("xl/drawings/drawing1.xml", drawing.as_bytes()),
            (
                "xl/drawings/_rels/drawing1.xml.rels",
                drawing_rels.as_bytes(),
            ),
            ("xl/charts/chart1.xml", &chart),
            ("xl/styles.xml", XLSX_STYLES.as_bytes()),
        ],
    )
}

/// A plain filled rectangle the recorded comparison's fixtures draw beside their graphic: a mark both the reference
/// and the engine draw alike, so the page carries ink even where the reference does not draw the
/// graphic itself.
const PPTX_RECORD_BAR: &str = concat!(
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Bar"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
    r#"<p:spPr><a:xfrm><a:off x="1270000" y="3175000"/><a:ext cx="2540000" cy="635000"/></a:xfrm>"#,
    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
    r#"<a:solidFill><a:srgbClr val="4472C4"/></a:solidFill></p:spPr></p:sp>"#,
);

/// The cached drawing part of a SmartArt diagram: two rounded rectangles with their labels.
const PPTX_DIAGRAM_DRAWING: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree>"#,
    r#"<dsp:sp modelId="{1}"><dsp:nvSpPr><dsp:cNvPr id="1" name="Shape 1"/>"#,
    r#"<dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr>"#,
    r#"<a:xfrm><a:off x="127000" y="127000"/><a:ext cx="1524000" cy="889000"/></a:xfrm>"#,
    r#"<a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>"#,
    r#"<a:solidFill><a:srgbClr val="4472C4"/></a:solidFill>"#,
    r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="2F5597"/></a:solidFill></a:ln>"#,
    r#"</dsp:spPr><dsp:style><a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef>"#,
    r#"<a:fillRef idx="2"><a:schemeClr val="accent1"/></a:fillRef>"#,
    r#"<a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef>"#,
    r#"<a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></dsp:style>"#,
    r#"<dsp:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/>"#,
    r#"<a:r><a:rPr lang="en-US" sz="1400" b="1"><a:solidFill><a:srgbClr val="FFFFFF"/>"#,
    r#"</a:solidFill></a:rPr><a:t>North</a:t></a:r></a:p></dsp:txBody></dsp:sp>"#,
    r#"<dsp:sp modelId="{2}"><dsp:nvSpPr><dsp:cNvPr id="2" name="Shape 2"/>"#,
    r#"<dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr>"#,
    r#"<a:xfrm><a:off x="1905000" y="127000"/><a:ext cx="1524000" cy="889000"/></a:xfrm>"#,
    r#"<a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>"#,
    r#"<a:solidFill><a:srgbClr val="ED7D31"/></a:solidFill>"#,
    r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="AE5A21"/></a:solidFill></a:ln>"#,
    r#"</dsp:spPr><dsp:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/>"#,
    r#"<a:r><a:rPr lang="en-US" sz="1400" b="1"><a:solidFill><a:srgbClr val="FFFFFF"/>"#,
    r#"</a:solidFill></a:rPr><a:t>South</a:t></a:r></a:p></dsp:txBody></dsp:sp>"#,
    r#"</dsp:spTree></dsp:drawing>"#,
);

/// A deck whose one slide holds a SmartArt diagram whose data part names the cached drawing, or
/// whose data part carries no drawing when `cached` is false.
fn pptx_diagram_record_deck(cached: bool) -> Vec<u8> {
    let slide = PptxSlide::new(pptx_slide(&format!(
        "{}{}",
        PPTX_RECORD_BAR,
        pptx_diagram_frame("rId3"),
    )))
    .with_rels(pptx_rel("rId3", "diagramData", "../diagrams/data1.xml"));
    let data = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<dgm:ptLst><dgm:pt modelId="{1}" type="node"><dgm:t><a:p><a:r><a:t>North</a:t>"#,
        r#"</a:r></a:p></dgm:t></dgm:pt><dgm:pt modelId="{2}" type="node"><dgm:t><a:p><a:r>"#,
        r#"<a:t>South</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#,
    );
    let data_rels = pptx_rels_of(&[(
        "rId1",
        "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing",
        "drawing1.xml",
    )]);
    let drawing = PPTX_DIAGRAM_DRAWING;
    let mut types = String::from(
        r#"<Override PartName="/ppt/diagrams/data1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml"/>"#,
    );
    let mut parts: Vec<(&str, &[u8])> = vec![("ppt/diagrams/data1.xml", data.as_bytes())];
    if cached {
        types.push_str(
            r#"<Override PartName="/ppt/diagrams/drawing1.xml" ContentType="application/vnd.ms-office.drawingml.diagramDrawing+xml"/>"#,
        );
        parts.push(("ppt/diagrams/_rels/data1.xml.rels", data_rels.as_bytes()));
        parts.push(("ppt/diagrams/drawing1.xml", drawing.as_bytes()));
    }
    pptx_deck(&[slide], "", &types, &parts)
}

/// A deck whose one slide holds a SmartArt diagram with a cached drawing.
#[must_use]
pub fn pptx_diagram_record() -> Vec<u8> {
    pptx_diagram_record_deck(true)
}

/// A deck whose one slide holds a SmartArt diagram with no cached drawing.
#[must_use]
pub fn pptx_diagram_no_cache_record() -> Vec<u8> {
    pptx_diagram_record_deck(false)
}

/// A deck whose one slide holds a 3-D model wrapped in alternate content: the choice names the
/// model and its raster poster, the fallback a picture of the model's rendering.
#[must_use]
pub fn pptx_model_record() -> Vec<u8> {
    let model = concat!(
        r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
        r#"xmlns:am3d="http://schemas.microsoft.com/office/drawing/2017/model3d">"#,
        r#"<mc:Choice Requires="am3d"><p:graphicFrame>"#,
        r#"<p:nvGraphicFramePr><p:cNvPr id="10" name="3D Model 1"/>"#,
        r#"<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
        r#"<p:xfrm><a:off x="1270000" y="635000"/><a:ext cx="2540000" cy="1905000"/></p:xfrm>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/drawing/2017/model3d">"#,
        r#"<am3d:model3d r:embed="rIdModel"><am3d:raster rName="Office3DRenderer" rVer="16.0">"#,
        r#"<am3d:blip r:embed="rIdPoster"/></am3d:raster></am3d:model3d>"#,
        r#"</a:graphicData></a:graphic></p:graphicFrame></mc:Choice>"#,
        r#"<mc:Fallback><p:pic>"#,
        r#"<p:nvPicPr><p:cNvPr id="11" name="3D Model Fallback"/>"#,
        r#"<p:cNvPicPr/><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rIdFallback"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1270000" y="635000"/>"#,
        r#"<a:ext cx="2540000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        r#"</mc:Fallback></mc:AlternateContent>"#,
    );
    let slide = PptxSlide::new(pptx_slide(model)).with_rels(format!(
        "{}{}{}",
        pptx_rel(
            "rIdModel",
            "http://schemas.microsoft.com/office/2017/06/relationships/model3d",
            "../media/model1.glb",
        ),
        pptx_rel("rIdPoster", "image", "../media/poster.png"),
        pptx_rel("rIdFallback", "image", "../media/fallback.png"),
    ));
    let types = concat!(
        r#"<Override PartName="/ppt/media/model1.glb" ContentType="model/gltf-binary"/>"#,
        r#"<Override PartName="/ppt/media/poster.png" ContentType="image/png"/>"#,
        r#"<Override PartName="/ppt/media/fallback.png" ContentType="image/png"/>"#,
    );
    pptx_deck(
        &[slide],
        "",
        types,
        &[
            ("ppt/media/model1.glb", b"glTF model bytes"),
            ("ppt/media/poster.png", &png()),
            ("ppt/media/fallback.png", &png()),
        ],
    )
}

/// A deck whose one slide holds an embedded object whose preview is a picture.
#[must_use]
pub fn pptx_object_preview_record() -> Vec<u8> {
    let frame = concat!(
        r#"<p:graphicFrame><p:nvGraphicFramePr>"#,
        r#"<p:cNvPr id="10" name="Object 1"/><p:cNvGraphicFramePr/><p:nvPr/>"#,
        r#"</p:nvGraphicFramePr><p:xfrm><a:off x="1270000" y="635000"/>"#,
        r#"<a:ext cx="2540000" cy="1905000"/></p:xfrm>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/presentationml/2006/ole">"#,
        r#"<p:oleObj r:id="rIdObj" progId="Excel.Sheet.12" name="Sheet1"><p:embed/>"#,
        r#"<p:pic><p:nvPicPr><p:cNvPr id="11" name="Object Preview"/>"#,
        r#"<p:cNvPicPr/><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rIdImg"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1270000" y="635000"/>"#,
        r#"<a:ext cx="2540000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        r#"</p:oleObj></a:graphicData></a:graphic></p:graphicFrame>"#,
    );
    let slide = PptxSlide::new(pptx_slide(frame)).with_rels(format!(
        "{}{}",
        pptx_rel("rIdObj", "oleObject", "../embeddings/oleObject1.bin"),
        pptx_rel("rIdImg", "image", "../media/preview.png"),
    ));
    let types = concat!(
        r#"<Override PartName="/ppt/embeddings/oleObject1.bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/>"#,
        r#"<Override PartName="/ppt/media/preview.png" ContentType="image/png"/>"#,
    );
    pptx_deck(
        &[slide],
        "",
        types,
        &[
            (
                "ppt/embeddings/oleObject1.bin",
                b"an embedded object's bytes",
            ),
            ("ppt/media/preview.png", &png()),
        ],
    )
}

/// A deck whose one slide holds an ink drawing wrapped in alternate content: the choice names the
/// ink content part, the fallback a still picture of it.
#[must_use]
pub fn pptx_ink_record() -> Vec<u8> {
    let ink = concat!(
        r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
        r#"<mc:Choice Requires="p14"><p:contentPart "#,
        r#"xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" "#,
        r#"r:id="rIdInk" p14:bwMode="auto"/></mc:Choice>"#,
        r#"<mc:Fallback><p:pic><p:nvPicPr>"#,
        r#"<p:cNvPr id="10" name="Ink 1"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rIdStill"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1270000" y="635000"/>"#,
        r#"<a:ext cx="2540000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        r#"</mc:Fallback></mc:AlternateContent>"#,
    );
    let slide = PptxSlide::new(pptx_slide(&format!("{PPTX_RECORD_BAR}{ink}"))).with_rels(format!(
        "{}{}",
        pptx_rel(
            "rIdInk",
            "http://schemas.microsoft.com/office/2016/09/relationships/ink",
            "../ink/ink1.xml",
        ),
        pptx_rel("rIdStill", "image", "../media/ink.png"),
    ));
    let types = concat!(
        r#"<Override PartName="/ppt/ink/ink1.xml" ContentType="application/inkml+xml"/>"#,
        r#"<Override PartName="/ppt/media/ink.png" ContentType="image/png"/>"#,
    );
    let inkml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<inkml:ink xmlns:inkml="http://www.w3.org/2003/InkML"><inkml:traceGroup/></inkml:ink>"#,
    );
    pptx_deck(
        &[slide],
        "",
        types,
        &[
            ("ppt/ink/ink1.xml", inkml.as_bytes()),
            ("ppt/media/ink.png", &png()),
        ],
    )
}

/// A deck whose one slide holds an embedded media frame whose still picture is a picture.
#[must_use]
pub fn pptx_media_frame_record() -> Vec<u8> {
    let picture = concat!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="10" name="Media 1"/>"#,
        r#"<p:cNvPicPr/><p:nvPr><p14:media "#,
        r#"xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" "#,
        r#"r:embed="rIdMedia"/></p:nvPr></p:nvPicPr>"#,
        r#"<p:blipFill><a:blip r:embed="rIdStill"/>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
        r#"<p:spPr><a:xfrm><a:off x="1270000" y="635000"/>"#,
        r#"<a:ext cx="2540000" cy="1905000"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
    );
    let slide = PptxSlide::new(pptx_slide(picture)).with_rels(format!(
        "{}{}",
        pptx_rel("rIdMedia", "video", "../media/video1.mp4"),
        pptx_rel("rIdStill", "image", "../media/still.png"),
    ));
    let types = concat!(
        r#"<Override PartName="/ppt/media/video1.mp4" ContentType="video/mp4"/>"#,
        r#"<Override PartName="/ppt/media/still.png" ContentType="image/png"/>"#,
    );
    pptx_deck(
        &[slide],
        "",
        types,
        &[
            ("ppt/media/video1.mp4", b"video bytes"),
            ("ppt/media/still.png", &png()),
        ],
    )
}

/// A deck with two embedded objects carrying no preview picture: one states its kind, the other
/// states none.
#[must_use]
pub fn pptx_objects_named_record() -> Vec<u8> {
    let frame = |id: u32, rel: &str, kind: &str, y: u32| {
        format!(
            concat!(
                r#"<p:graphicFrame><p:nvGraphicFramePr>"#,
                r#"<p:cNvPr id="{id}" name="Object {id}"/><p:cNvGraphicFramePr/><p:nvPr/>"#,
                r#"</p:nvGraphicFramePr><p:xfrm><a:off x="1270000" y="{y}"/>"#,
                r#"<a:ext cx="2540000" cy="1270000"/></p:xfrm>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/presentationml/2006/ole">"#,
                r#"<p:oleObj r:id="{rel}" {kind} name="Object {id}"><p:embed/></p:oleObj>"#,
                r#"</a:graphicData></a:graphic></p:graphicFrame>"#,
            ),
            id = id,
            y = y,
            rel = rel,
            kind = kind,
        )
    };
    let shapes = format!(
        "{}{}",
        frame(10, "rIdObj1", r#"progId="Excel.Sheet.12""#, 635_000),
        frame(11, "rIdObj2", "", 2_540_000),
    );
    let slide = PptxSlide::new(pptx_slide(&shapes)).with_rels(format!(
        "{}{}",
        pptx_rel("rIdObj1", "oleObject", "../embeddings/oleObject1.bin"),
        pptx_rel("rIdObj2", "oleObject", "../embeddings/oleObject2.bin"),
    ));
    let types = concat!(
        r#"<Override PartName="/ppt/embeddings/oleObject1.bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/>"#,
        r#"<Override PartName="/ppt/embeddings/oleObject2.bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/>"#,
    );
    pptx_deck(
        &[slide],
        "",
        types,
        &[
            ("ppt/embeddings/oleObject1.bin", b"first object's bytes"),
            ("ppt/embeddings/oleObject2.bin", b"second object's bytes"),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::deflate_fixed;

    #[test]
    fn the_fixed_huffman_encoder_round_trips_through_the_object_models_decoder() {
        // The fixture's container must decode to exactly the bytes it was built from.
        let mut payload = b"12 0 13 4 ".to_vec();
        payload.extend_from_slice(b"<< /Type /Page >> << /Type /Pages >>");
        payload.extend(std::iter::repeat_n(b' ', 70_000));
        let compressed = deflate_fixed(&payload);
        let mut dict = lopdf::Dictionary::new();
        dict.set("Filter", lopdf::Object::Name(b"FlateDecode".to_vec()));
        dict.set(
            "Length",
            lopdf::Object::Integer(i64::try_from(compressed.len()).expect("a small stream")),
        );
        let stream = lopdf::Stream::new(dict, compressed);
        assert_eq!(
            stream.decompressed_content().expect("a zlib stream"),
            payload
        );
    }
}

#[cfg(test)]
mod formula_tests {
    use super::*;
    use crate::reading::Reading;

    /// The note a reading states when a random function derived its seed from the document.
    const SEED_DERIVED: &str =
        "the random functions used a seed derived from the shape of the document's formulas";

    /// One formula workbook's name, its bytes, the lines its reading must print and the notes it
    /// must state.
    type FormulaCase = (&'static str, Vec<u8>, Vec<String>, &'static [&'static str]);

    /// The lines a reading must print, owned because one of them states a generated formula rather
    /// than a typed one.
    fn printed(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// The reading of one generated workbook: its text and its notes.
    fn reading_of(name: &str, bytes: &[u8]) -> (String, Vec<String>) {
        let dir = tempfile::TempDir::new().expect("a temporary directory");
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).expect("write the workbook");
        match crate::reading::read(&path, name, dir.path()) {
            Reading::Text { text, notes, .. } => (text, notes),
            other => panic!("{name} must read as text, got {other:?}"),
        }
    }

    #[test]
    fn the_formula_documents_print_their_computed_cells() {
        let cases: &[FormulaCase] = &[
            (
                "formulas.xlsx",
                xlsx_formulas(),
                printed(&[
                    "A3: 3 (=SUM(A1:A2)) (computed)",
                    "B1: 0.3 (=0.1+0.2) (computed)",
                    "B2: #DIV/0! (=1/0) (computed)",
                    "A1: =TODAY() (not computed: a volatile function with no instant stated)",
                    "C2: =CONVERT(1,2,3) (not computed: CONVERT is not implemented)",
                    "C3: #NAME? (=NOSUCHFUNC(1)) (computed)",
                    "C4: 02-29-24 (=DATE(2024,2,29)) (computed)",
                    "C5: 2024-02-29 (=TEXT(C4,\"yyyy-mm-dd\")) (computed)",
                    "D1: 3 (=A1+A2) (the file states 99)",
                    "D2: =\"\" (computed: nothing)",
                    "E1: 2 (=A1*2) (computed)",
                    "E2: 4 (=A2*2) (computed)",
                    "E3: 6 (=A3*2) (computed)",
                    "G1: 1 (=SEQUENCE(3)) (computed) (spills G1:G3)",
                    "H1: 6 (=SUM(A1:A3)) (computed)",
                    "I1: 12 (=H1*2) (computed)",
                    "J1: 42 (=Lookup!A1+1) (computed)",
                    "K1: 9.9993896484375 (=(K1+10)/2) (computed)",
                    "L1: 2 (=Rate*2) (computed)",
                    "B5: 42 (=VLOOKUP(41,Lookup!A1:B1,2,FALSE)) (computed)",
                    "A8: 2 (=_xlfn._xlws.FILTER(Calc!A1:A3,Calc!A1:A3>1)) (computed) (spills A8:A9)",
                    "B8: 1 (=_xlfn.SINGLE(Calc!A1)) (computed)",
                    "C8: 6 (=SUM(_xlfn.ANCHORARRAY(G1))) (computed)",
                    "D8: 1-2-3 (=_xlfn.TEXTJOIN(\"-\",TRUE,Calc!A1:A3)) (computed)",
                    "Sheet \"Lookup\":",
                    "A1: 41",
                    "Rate: Calc!$A$1",
                    "LocalRate (sheet \"Lookup\"): Lookup!$A$1",
                ]),
                &[],
            ),
            (
                "formulas-dates.xlsx",
                xlsx_formulas_dates(),
                printed(&[
                    "A1: 01-01-24 (=DATE(2024,1,1)) (computed)",
                    "B1: 2024-1-1 (=YEAR(A1)&\"-\"&MONTH(A1)&\"-\"&DAY(A1)) (computed)",
                    "C1: 01-01-04 (=DATE(1904,1,1)) (computed)",
                ]),
                &[],
            ),
            (
                "formulas-macro.xlsx",
                xlsx_formulas_macro(),
                printed(&[
                    "A1: =MyUDF(1) (not computed: a macro function)",
                    "A2: =CONVERT(1,2,3) (not computed: CONVERT is not implemented)",
                    "Sheet \"Macro\":",
                    "A1: =1+1 (not computed: an XLM macro sheet)",
                ]),
                &[],
            ),
            (
                "formulas-external.xlsx",
                xlsx_formulas_external(),
                printed(&[
                    "A1: =[Book1.xlsx]Sheet1!A1 (not computed: a reference to another workbook)",
                ]),
                &[],
            ),
            (
                "formulas-hidden.xlsx",
                xlsx_formulas_hidden(),
                printed(&[
                    "A1: 42 (=Lookup!A1+1) (computed)",
                    "B1: =B1+1 (not computed: a circular reference and the workbook does not iterate)",
                    "Sheet \"Lookup\" (hidden):",
                    "A1: 41",
                ]),
                &[],
            ),
            (
                "formulas-tables.xlsx",
                xlsx_formulas_tables(),
                {
                    let mut lines = printed(&[
                        "B2: 20 (data table)",
                        "B3: 30",
                        "B4: 40",
                        "Sheet \"Records\":",
                        "D1: 66 (=SUM(Table1)) (computed)",
                        "D2: 3 (=ROWS(Table1)) (computed)",
                        "D3: 66 (=SUM(Table1[#Data])) (computed)",
                        "D4: 6 (=COUNT(Table1[#Data])) (computed)",
                        "D5: 60 (=SUM(Table1[Value])) (computed)",
                        "D6: 66 (=SUM(Table1[#All])) (computed)",
                        "B1: 2 (=A1:A3*2) (spills B1:B3)",
                        "A1: 1 (=SEQUENCE(3)) (computed) (spills A1:A3)",
                        "C1: #SPILL! (=SEQUENCE(3)) (computed)",
                        "D1: #SPILL! (=C1) (computed)",
                        "F1: #SPILL! (=SUM(C1)) (computed)",
                        "G1: #SPILL! (=C1#) (computed)",
                        // An array wider than the sheet: Excel answers #SPILL! rather than placing a
                        // cell past column XFD.
                        "E1: #SPILL! (=SEQUENCE(1,20000)) (computed)",
                        "A1: #DIV/0! (=1/0) (computed)",
                        "A1: 45000 (=TODAY()) (the file's stored value) (not computed: a volatile function with no instant stated)",
                        // The random value is derived from the shape of the workbook's formulas, so this
                        // asserts the line's shape; the recorded comparison pins the value.
                        "(=RAND()) (computed)",
                        "A7: #NAME? (=FIELD()) (the file states #FIELD!)",
                        "A8: 2 (=1+1) (the file states #CALC!)",
                        "A9: =1+ (not computed: the formula is not one the engine can read)",
                        "A10: =NOSUCHTABLE[Column] (not computed: a structured reference the engine cannot resolve)",
                        "A11: =SEQUENCE(2000000) (not computed: the array is larger than the engine's bound)",
                        // The workbook states ten passes and a change too small to reach, so the last
                        // pass's value is the answer, as it is Excel's.
                        "A12: 10 (=A12+1) (computed)",
                    ]);
                    // The depth-bound case is a generated formula, so its line is built rather than
                    // typed: the assertion states the whole formula and the reason it is uncomputed.
                    lines.push(format!(
                        "A13: ={} (not computed: the formula is nested past the engine's depth bound)",
                        nested_formula()
                    ));
                    lines
                },
                &[SEED_DERIVED],
            ),
            (
                "formulas-families.xlsx",
                xlsx_formulas_families(),
                printed(&[
                    "B2: 1024 (=POWER(2,10)) (computed)",
                    // A window of the data, its first rows' addresses, and a branch that is a range.
                    "D2: 1 (=_xlfn.TAKE(Data!A1:A4,2)) (computed) (spills D2:D3)",
                    "D5: 3 (=_xlfn.DROP(Data!A1:A4,2)) (computed) (spills D5:D6)",
                    "D8: $A$1 (=ADDRESS({1;2},1)) (computed) (spills D8:D9)",
                    "D11: 1 (=IF(Data!A1>0,Data!A1:A4,0)) (computed) (spills D11:D14)",
                    // Counting skips an error where a total refuses it, and a conditional total
                    // reads a range branch rather than intersecting it.
                    "C2: 2 (=COUNT(Data!C1:C3)) (computed)",
                    "C3: 0 (=COUNTBLANK(Data!C1:C3)) (computed)",
                    "C4: 7 (=SUM(IF(Data!A1:A4>2,Data!A1:A4,0))) (computed)",
                    "C5: 5 (=SUM(IFERROR(Data!C1:C3,1))) (computed)",
                    // What the engine can know about a cell, a workbook and an error, and the two
                    // aggregates that take the whole of what they are given.
                    "C6: 3 (=CELL(\"row\",Data!A3)) (computed)",
                    "C8: 2 (=ERROR.TYPE(Data!C2)) (computed)",
                    "C9: 4 (=SUM({1,\"2\",3})) (computed)",
                    "C10: 6 (=GCD(12,18,24)) (computed)",
                    "C11: 12 (=LCM(4,6)) (computed)",
                    // A place above the value leaves nothing to keep.
                    "C12: 0 (=ROUND(5,-2)) (computed)",
                    "C13: 0 (=ROUND(123,-16)) (computed)",
                    "C14: =CELL(\"width\") (not computed: the answer is the caller's environment — a file name, a directory or a column width — which the engine does not read)",
                    // An argument a caller may write an array in answers one value per element: a
                    // criteria array, a rank, an index, a lookup value, a stack of choices, and a
                    // reference that answers one number per row it covers.
                    "B15: 5 (=SUM(COUNTIF(Data!A1:A4,{\">1\",\">2\"}))) (computed)",
                    "B16: 7 (=SUM(LARGE(Data!A1:A4,{1,2}))) (computed)",
                    "B17: 3 (=SUM(INDEX(Data!A1:A4,{1,2}))) (computed)",
                    "B18: 30 (=SUM(VLOOKUP({1,2},Data!A1:B4,2,FALSE))) (computed)",
                    "B19: 10 (=SUM(ROW(Data!A1:A4))) (computed)",
                    "C19: 6 (=SUM(COLUMN(Data!A1:C1))) (computed)",
                    "B20: 110 (=SUM(CHOOSE({1;2},Data!A1:A4,Data!B1:B4))) (computed)",
                    "C20: 3 (=ROW(INDIRECT(\"Data!A3\"))) (computed)",
                    // A row or column named by an array index answers the whole block it names.
                    "B21: 33 (=SUM(INDEX(Data!A1:B4,{1;2}))) (computed)",
                    "C21: 110 (=SUM(INDEX(Data!A1:B4,0,{1,2}))) (computed)",
                    "B22: 22 (=SUM(VLOOKUP(2,Data!A1:B4,{1,2},FALSE))) (computed)",
                    "C22: 30 (=SUM(HLOOKUP(10,Data!A1:B4,{1,2},FALSE))) (computed)",
                    "B23: 22 (=SUM(_xlfn.XLOOKUP(2,Data!A1:A4,Data!A1:B4))) (computed)",
                    "C23: 33 (=SUM(_xlfn.XLOOKUP({1,2},Data!A1:A4,Data!A1:B4))) (computed)",
                    // A name a `LET` binds takes what it is given, and a reference to a spill's
                    // anchor is the cell rather than the array it spills.
                    "D25: 1 (=LET(x,Data!A1:A3,x)) (computed) (spills D25:D27)",
                    "H1: 1 (=SEQUENCE(3)) (computed) (spills H1:H3)",
                    "B24: 10 (=LET(r,Data!A1:A4,SUM(r))) (computed)",
                    "C24: 2.5 (=LET(r,Data!A1:A4,AVERAGE(r))) (computed)",
                    "B25: 10 (=SUM(LET(x,Data!A1:A4,x))) (computed)",
                    "C25: 20 (=LET(x,Data!A1:A4,SUM(x*2))) (computed)",
                    "B28: 1 (=SUM(H1)) (computed)",
                    "C28: 2 (=H1+1) (computed)",
                    // An approximate match is the next larger value for a mode of one and the next
                    // smaller for minus one.
                    "B26: 30 (=_xlfn.XLOOKUP(2.5,Data!A1:A4,Data!B1:B4,,1)) (computed)",
                    "C26: 20 (=_xlfn.XLOOKUP(2.5,Data!A1:A4,Data!B1:B4,,-1)) (computed)",
                    "B27: 3 (=_xlfn.XMATCH(2.5,Data!A1:A4,1)) (computed)",
                    "C27: 2 (=_xlfn.XMATCH(2.5,Data!A1:A4,-1)) (computed)",
                    // Ranges that do not line up are refused, and a sort index is a position.
                    "B29: #VALUE! (=SUMIFS(Data!B1:B4,Data!A1:A3,\">1\")) (computed)",
                    "C29: #VALUE! (=SORT(Data!A1:A4,-1)) (computed)",
                    // A negative multiple rounds by its own rule: `CEILING` away from zero and
                    // `FLOOR` toward it.
                    "B30: -3 (=CEILING(-2.5,-1)) (computed)",
                    "C30: -3 (=CEILING(-2.1,-1)) (computed)",
                    "D30: -2 (=FLOOR(-2.5,-1)) (computed)",
                ]),
                &[],
            ),
            (
                "formulas-witnesses.xlsx",
                xlsx_formulas_witnesses(),
                printed(&["A2: ABS"]),
                &[],
            ),
            (
                "formulas-bounds.xlsx",
                xlsx_formulas_bounds(),
                printed(&[
                    "(not computed: the formula's text is longer than the engine's bound)",
                    "(not computed: a call states more arguments than the engine's bound)",
                ]),
                &[],
            ),
            (
                "escapes.xlsx",
                xlsx_escapes(),
                printed(&[
                    "Sheet \"Data\":",
                    // The number, the text and the stale cache all read as the characters the file
                    // spells: `_x0031_` is one, `a_x0001_b` holds U+0001, and the formula over the
                    // defined name `R_x0061_te` computes 2 where the file states 3.
                    "A1: 1",
                    "B1: a\u{1}b",
                    "C1: 2 (=Rate*2) (the file states 3)",
                    "D1: a\u{1}b! (=B1&\"!\") (the file states nothing)",
                    // A text that spells the escape is the text it spells.
                    "E1: _x0001_",
                    "Sheet \"Tables\":",
                    "A1: Name",
                    "C1: 3 (=SUM(Table[Name])) (computed)",
                    "Rate: Data!$A$1",
                ]),
                &[],
            ),
            (
                "formulas-derived.xlsx",
                xlsx_formulas_derived(),
                printed(&[
                    // A legacy array formula entered over a rectangle: the anchor states the
                    // formula and its range, the cells below state only the values they last held,
                    // and the engine fills the whole rectangle.
                    "B1: 2 (=A1:A3*2) (spills B1:B3)",
                    "C1: 12 (=SUM(B1:B3)) (computed)",
                    "D1: 6 (=SUM(A1:A3)) (computed number, format not shown) (computed)",
                    "E1: 2x (=B1&\"x\") (the file states nothing)",
                    "B2: 4 (the file states 40)",
                    "B3: 6 (the file states 60)",
                    // A dynamic array's own range, the file's wider declaration beside it, and the
                    // cell beyond the result as the file states it.
                    "G1: 1 (={1;2}) (computed) (spills G1:G2) (the file declares G1:G5)",
                    "G3: 77",
                    // A single-cell dynamic array declares three cells and fills one: no range is
                    // spilled, and the file's claim is named.
                    "H1: 6 (=SUM(A1:A3)) (computed) (the file declares H1:H3)",
                    "I1: 3 (=A1:A2*2+1) (computed) (spills I1:I2)",
                    "I2: 5 (the file states 0)",
                    // A dynamic array fills the cells its result reaches, and the file's narrower
                    // claim is named beside the range filled.
                    "J1: 1 (=SEQUENCE(3)) (computed) (spills J1:J3) (the file declares J1)",
                    // A legacy array formula's one answer repeats across its whole rectangle.
                    "K1: 6 (=SUM(A1:A3)) (computed) (spills K1:K2)",
                    "K2: 6 (the file states 0)",
                    "L1: 6 (={6}) (computed) (spills L1:L2)",
                    "L2: 6 (the file states 0)",
                    "M1: 1x (=A1&\"x\") (computed) (spills M1:M2)",
                    "M2: 1x (the file states nothing)",
                    "N1: #DIV/0! (=1/0) (computed) (spills N1:N2)",
                    "N2: #DIV/0! (the file states 0)",
                    // A result shorter than the rectangle it was entered over leaves `#N/A` in the
                    // surplus, and a formula reading that cell answers the error.
                    "O1: 7 (={7;8}) (computed) (spills O1:O3)",
                    "O2: 8 (the file states 0)",
                    "O3: #N/A (the file states 0)",
                    "P1: #N/A (=O3+1) (computed)",
                    // A block entered over a two-by-two rectangle: each cell holds its own element.
                    "Q1: 1 (={1,2;3,4}) (computed) (spills Q1:R2)",
                    "Q2: 3 (the file states 0)",
                    "R2: 4 (the file states 0)",
                    // An array that answers an error fills nothing: its declaration stands, and the
                    // cell below it keeps the value the file states, marked as the file's.
                    "S1: #CALC! (=FILTER(A1:A3,A1:A3>9)) (computed) (the file declares S1:S2)",
                    "S2: 0 (the file's stored value)",
                ]),
                &[],
            ),
        ];
        for (name, bytes, expected, expected_notes) in cases {
            let (text, notes) = reading_of(name, bytes);
            for line in expected {
                assert!(
                    text.contains(line.as_str()),
                    "{name} must print {line:?}; its reading is:\n{text}\nnotes: {notes:?}"
                );
            }
            assert_eq!(
                notes, *expected_notes,
                "{name} states these notes and no others; its reading is:\n{text}"
            );
        }
    }
}
