//! Artwork normalisation helpers.
//!
//! Embedded album art is frequently stored at 1000–2000 px even though the
//! player never draws it larger than a few hundred px. GPUI keeps every
//! decoded image in its asset cache, so an original-size cover costs several
//! MiB per track. Downscaling once, before the bytes become an `Image`, keeps
//! both the decoded cache and the image atlas small.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat as DecoderFormat};

/// Largest edge kept for artwork that is used as a cover/now-playing image.
pub const ARTWORK_MAX_EDGE: u32 = 800;

/// Returns a display-sized copy of `bytes` when they contain a large JPEG or
/// PNG. Other formats (and already-small images) are returned unchanged.
pub fn downscale(bytes: Vec<u8>, content_type: &str, max_edge: u32) -> (String, Vec<u8>) {
    let content_type = content_type.to_owned();
    let Ok(format) = image::guess_format(&bytes) else {
        return (content_type, bytes);
    };
    // Animated images must keep their frames intact.
    if !matches!(format, DecoderFormat::Jpeg | DecoderFormat::Png) {
        return (content_type, bytes);
    }
    let Ok(image) = image::load_from_memory_with_format(&bytes, format) else {
        return (content_type, bytes);
    };
    if image.width() <= max_edge && image.height() <= max_edge {
        return (content_type, bytes);
    }
    let resized = image.resize(max_edge, max_edge, image::imageops::FilterType::Lanczos3);
    let mut encoded = Cursor::new(Vec::new());
    let mime = if resized.color().has_alpha() {
        if resized.write_to(&mut encoded, DecoderFormat::Png).is_err() {
            return (content_type, bytes);
        }
        "image/png"
    } else {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 85);
        if encoder
            .encode_image(&DynamicImage::ImageRgb8(resized.to_rgb8()))
            .is_err()
        {
            return (content_type, bytes);
        }
        "image/jpeg"
    };
    (mime.to_owned(), encoded.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(size: u32, format: DecoderFormat) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(size, size, image::Rgb([24, 42, 96]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn oversized_jpeg_is_downscaled() {
        let (mime, bytes) = downscale(encoded(1600, DecoderFormat::Jpeg), "image/jpeg", 800);
        assert_eq!(mime, "image/jpeg");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert!(decoded.width() <= 800 && decoded.height() <= 800);
    }

    #[test]
    fn transparent_png_stays_png() {
        let image = image::RgbaImage::from_pixel(1600, 900, image::Rgba([1, 2, 3, 128]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, DecoderFormat::Png).unwrap();
        let (mime, bytes) = downscale(bytes.into_inner(), "image/png", 800);
        assert_eq!(mime, "image/png");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert!(decoded.width() <= 800 && decoded.height() <= 800);
    }

    #[test]
    fn small_artwork_is_left_alone() {
        let original = encoded(128, DecoderFormat::Jpeg);
        let (_, bytes) = downscale(original.clone(), "image/jpeg", 800);
        assert_eq!(bytes, original);
    }
}
