use std::sync::Arc;

use dtk_gpui::theme::Palette;
use gpui_kit::{
    AnyElement, Image, ImageFormat, ImageSource, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, img, px,
};

use super::{
    icons::{self, IconName},
    theme,
};

/// Draws a cover image (or a neutral placeholder) with DTK rounded corners.
pub fn cover(image: Option<&Arc<Image>>, size: f32, radius: f32, p: &Palette) -> AnyElement {
    match image {
        Some(image) => img(ImageSource::Image(image.clone()))
            .size(px(size))
            .rounded(px(radius))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => placeholder(size, radius, p),
    }
}

pub fn placeholder(size: f32, radius: f32, p: &Palette) -> AnyElement {
    gpui_kit::div()
        .size(px(size))
        .flex_none()
        .rounded(px(radius))
        .bg(if p.color_type.is_dark() {
            gpui_kit::rgba(0xffffff12)
        } else {
            gpui_kit::rgba(0x0000000f)
        })
        .flex()
        .items_center()
        .justify_center()
        .child(icons::icon(
            IconName::Music,
            (size * 0.32).clamp(12., 48.),
            theme::muted(p),
        ))
        .into_any_element()
}

/// Builds a GPUI image from encoded bytes (covers fetched from the CDN).
pub fn from_bytes(bytes: Vec<u8>, content_type: &str, _key: &str) -> Option<Arc<Image>> {
    decode(bytes, content_type, crate::utils::image::ARTWORK_MAX_EDGE)
}

/// Builds a small GPUI image for the track-table cover column.
pub fn thumbnail(bytes: Vec<u8>, content_type: &str, max_edge: u32) -> Option<Arc<Image>> {
    decode(bytes, content_type, max_edge)
}

fn decode(bytes: Vec<u8>, content_type: &str, max_edge: u32) -> Option<Arc<Image>> {
    let (content_type, bytes) = crate::utils::image::downscale(bytes, content_type, max_edge);
    let format = ImageFormat::from_mime_type(&content_type).unwrap_or(ImageFormat::Jpeg);
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// Reads and decodes a cover file from disk.
pub fn from_file(path: &std::path::Path) -> Option<Arc<Image>> {
    let bytes = std::fs::read(path).ok()?;
    let content_type = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    from_bytes(bytes, content_type, "")
}
