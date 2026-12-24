use std::fmt;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use zune_jpeg::JpegDecoder;
use zune_jpeg::JpegScale;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::classify::{ImageTooLarge, check_image_size_guard};

#[derive(Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub rgba: Vec<u8>,
}

impl fmt::Debug for DecodedImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DecodedImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("source_width", &self.source_width)
            .field("source_height", &self.source_height)
            .field("rgba_len", &self.rgba.len())
            .finish()
    }
}

#[must_use]
pub fn fit_within(source: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let (sw, sh) = (source.0.max(1), source.1.max(1));
    let (mw, mh) = (max.0.max(1), max.1.max(1));
    if sw <= mw && sh <= mh {
        return (sw, sh);
    }
    let (sw64, sh64, mw64, mh64) = (u64::from(sw), u64::from(sh), u64::from(mw), u64::from(mh));
    if mw64 * sh64 <= mh64 * sw64 {
        let h = (sh64 * mw64 + sw64 / 2) / sw64;
        (mw, clamp_dim(h))
    } else {
        let w = (sw64 * mh64 + sh64 / 2) / sh64;
        (clamp_dim(w), mh)
    }
}

fn clamp_dim(value: u64) -> u32 {
    u32::try_from(value.max(1)).unwrap_or(u32::MAX)
}

pub fn decode_file(path: &Path, max: (u32, u32)) -> Result<DecodedImage, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("cannot open image: {err}"))?;
    decode_bytes(&bytes, max)
}

pub fn decode_bytes(bytes: &[u8], max: (u32, u32)) -> Result<DecodedImage, String> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        && let Some(decoded) = decode_jpeg_scaled(bytes, max)?
    {
        return Ok(decoded);
    }
    decode_generic(bytes, max)
}

#[must_use]
pub fn jpeg_scale_for(source: (u32, u32), target: (u32, u32)) -> Option<JpegScale> {
    [JpegScale::Eighth, JpegScale::Quarter, JpegScale::Half]
        .into_iter()
        .find(|scale| {
            let (num, den) = (scale.numerator() as u64, scale.denominator() as u64);
            let scaled = |dim: u32| (u64::from(dim) * num).div_ceil(den);
            scaled(source.0) >= u64::from(target.0) && scaled(source.1) >= u64::from(target.1)
        })
}

fn jpeg_options() -> DecoderOptions {
    DecoderOptions::default()
        .set_strict_mode(false)
        .set_max_width(usize::MAX)
        .set_max_height(usize::MAX)
}

fn decode_jpeg_scaled(bytes: &[u8], max: (u32, u32)) -> Result<Option<DecodedImage>, String> {
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), jpeg_options());
    if decoder.decode_headers().is_err() {
        return Ok(None);
    }
    let Some((width, height)) = decoder.dimensions() else {
        return Ok(None);
    };
    let (Ok(source_width), Ok(source_height)) = (u32::try_from(width), u32::try_from(height)) else {
        return Ok(None);
    };
    check_image_size_guard(source_width, source_height).map_err(ImageTooLarge::message)?;
    let target = fit_within((source_width, source_height), max);
    let Some(scale) = jpeg_scale_for((source_width, source_height), target) else {
        return Ok(None);
    };
    let options = decoder
        .options()
        .jpeg_set_out_colorspace(ColorSpace::RGBA)
        .jpeg_set_scale(scale);
    decoder.set_options(options);
    let Ok(pixels) = decoder.decode() else {
        return Ok(None);
    };
    if decoder.output_colorspace() != Some(ColorSpace::RGBA) {
        return Ok(None);
    }
    let Some((out_w, out_h)) = decoder.output_dimensions() else {
        return Ok(None);
    };
    let (Ok(out_w), Ok(out_h)) = (u32::try_from(out_w), u32::try_from(out_h)) else {
        return Ok(None);
    };
    let Some(image) = RgbaImage::from_raw(out_w, out_h, pixels) else {
        return Ok(None);
    };
    Ok(Some(finish(
        DynamicImage::ImageRgba8(image),
        (source_width, source_height),
        target,
    )))
}

fn decode_generic(bytes: &[u8], max: (u32, u32)) -> Result<DecodedImage, String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|err| format!("cannot read image: {err}"))?;
    if reader.format().is_none() {
        return Err("unrecognized image format".to_owned());
    }
    let decoder = reader
        .into_decoder()
        .map_err(|err| format!("cannot decode image: {err}"))?;
    let source = decoder.dimensions();
    check_image_size_guard(source.0, source.1).map_err(ImageTooLarge::message)?;
    let image = DynamicImage::from_decoder(decoder).map_err(|err| format!("cannot decode image: {err}"))?;
    Ok(finish(image, source, fit_within(source, max)))
}

fn finish(image: DynamicImage, source: (u32, u32), target: (u32, u32)) -> DecodedImage {
    let image = if (image.width(), image.height()) == target {
        image
    } else {
        image.thumbnail_exact(target.0, target.1)
    };
    let rgba = image.into_rgba8();
    DecodedImage {
        width: rgba.width(),
        height: rgba.height(),
        source_width: source.0,
        source_height: source.1,
        rgba: rgba.into_raw(),
    }
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    fn encoded(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
        let image = RgbaImage::from_fn(width, height, |x, y| {
            Rgba([x.to_le_bytes()[0], y.to_le_bytes()[0], 128, 255])
        });
        let image = if matches!(format, ImageFormat::Jpeg) {
            DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image).into_rgb8())
        } else {
            DynamicImage::ImageRgba8(image)
        };
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).expect("encode");
        out.into_inner()
    }

    #[test]
    fn fit_keeps_small_images_and_aspect_ratio() {
        assert_eq!(fit_within((100, 50), (1600, 900)), (100, 50));
        assert_eq!(fit_within((6000, 4000), (1600, 900)), (1350, 900));
        assert_eq!(fit_within((4000, 1000), (1600, 900)), (1600, 400));
        assert_eq!(fit_within((10_000, 1), (100, 100)), (100, 1));
        assert_eq!(fit_within((0, 0), (0, 0)), (1, 1));
    }

    #[test]
    fn decodes_every_supported_format() {
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::WebP,
            ImageFormat::Bmp,
        ] {
            let bytes = encoded(format, 40, 20);
            let decoded = decode_bytes(&bytes, (1600, 900)).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!((decoded.width, decoded.height), (40, 20), "{format:?}");
            assert_eq!((decoded.source_width, decoded.source_height), (40, 20));
            assert_eq!(decoded.rgba.len(), 40 * 20 * 4);
        }
    }

    #[test]
    fn downscales_to_the_target_and_keeps_the_source_size() {
        let bytes = encoded(ImageFormat::Png, 400, 200);
        let decoded = decode_bytes(&bytes, (100, 100)).expect("decode");
        assert_eq!((decoded.width, decoded.height), (100, 50));
        assert_eq!((decoded.source_width, decoded.source_height), (400, 200));
        assert_eq!(decoded.rgba.len(), 100 * 50 * 4);
    }

    #[test]
    fn rgb_sources_become_opaque_rgba() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 2, Rgb([10, 20, 30])));
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).expect("encode");
        let decoded = decode_bytes(out.get_ref(), (10, 10)).expect("decode");
        assert_eq!(&decoded.rgba[..4], &[10, 20, 30, 255]);
    }

    #[test]
    fn corrupt_and_unknown_data_are_errors() {
        let mut bytes = encoded(ImageFormat::Png, 40, 20);
        bytes.truncate(60);
        assert!(decode_bytes(&bytes, (100, 100)).is_err());
        let err = decode_bytes(b"definitely not an image", (100, 100)).unwrap_err();
        assert_eq!(err, "unrecognized image format");
    }

    #[test]
    fn images_over_50_megapixels_are_refused_before_decoding() {
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&10_000i32.to_le_bytes());
        bmp.extend_from_slice(&6_000i32.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&[0u8; 24]);
        let err = decode_bytes(&bmp, (1600, 900)).unwrap_err();
        assert_eq!(err, "image too large: 10000x6000 (60.0 MP exceeds 50 MP limit)");
    }

    #[test]
    fn missing_file_is_an_error() {
        let err = decode_file(Path::new("/nonexistent/clifexp/a.png"), (10, 10)).unwrap_err();
        assert!(err.starts_with("cannot open image:"), "{err}");
    }

    #[test]
    fn jpeg_scale_is_the_strongest_reduction_that_still_covers_the_target() {
        assert_eq!(
            jpeg_scale_for((6000, 4000), (1350, 900)),
            Some(JpegScale::Quarter)
        );
        assert_eq!(jpeg_scale_for((6000, 4000), (600, 400)), Some(JpegScale::Eighth));
        assert_eq!(jpeg_scale_for((6000, 4000), (2400, 1600)), Some(JpegScale::Half));
        assert_eq!(jpeg_scale_for((1600, 900), (1600, 900)), None);
    }

    #[test]
    fn large_jpegs_decode_scaled_to_the_exact_target() {
        let bytes = encoded(ImageFormat::Jpeg, 1200, 800);
        let decoded = decode_bytes(&bytes, (300, 300)).expect("decode");
        assert_eq!((decoded.width, decoded.height), (300, 200));
        assert_eq!((decoded.source_width, decoded.source_height), (1200, 800));
        assert_eq!(decoded.rgba.len(), 300 * 200 * 4);
        assert!(decoded.rgba.iter().skip(3).step_by(4).all(|&alpha| alpha == 255));
    }

    #[test]
    fn corrupt_jpeg_body_is_an_error() {
        let mut bytes = encoded(ImageFormat::Jpeg, 1200, 800);
        let keep = bytes.len() / 3;
        bytes.truncate(keep);
        bytes.extend_from_slice(&[0xFF, 0xD9]);
        let _ = decode_bytes(&bytes, (300, 300));
        assert!(decode_bytes(&bytes[..40], (300, 300)).is_err());
    }

    #[test]
    fn debug_hides_the_pixel_buffer() {
        let decoded = DecodedImage {
            width: 1,
            height: 1,
            source_width: 1,
            source_height: 1,
            rgba: vec![0; 4],
        };
        assert!(format!("{decoded:?}").contains("rgba_len: 4"));
    }
}
