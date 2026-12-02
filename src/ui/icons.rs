//! Icon helpers.
//!
//! Action/transport glyphs come from the Lucide catalog bundled with GPUI Kit
//! (DTK's own icon themes do not ship media controls); tints always come from
//! the DTK palette. The application logo is an embedded SVG asset.

use dtk_gpui::theme::Palette;
use gpui_kit::component::Icon;
use gpui_kit::{AnyElement, Hsla, IntoElement, ParentElement, Styled, px};

pub use gpui_kit::assets::IconName;

use super::theme;

pub fn icon(name: IconName, size: f32, color: Hsla) -> Icon {
    Icon::new(name).text_color(color).size(px(size))
}

pub fn primary(p: &Palette, name: IconName, size: f32) -> Icon {
    icon(name, size, theme::text(p))
}

pub fn muted(p: &Palette, name: IconName, size: f32) -> Icon {
    icon(name, size, theme::muted(p))
}

pub fn accent(p: &Palette, name: IconName, size: f32) -> Icon {
    icon(name, size, theme::accent(p))
}

pub fn on_accent(p: &Palette, name: IconName, size: f32) -> Icon {
    icon(name, size, theme::on_accent(p))
}

/// The application logo. GPUI paints SVGs as a single-color mask, so the
/// brand mark is composed from a rounded accent tile and a Lucide glyph.
pub fn logo(size: f32) -> AnyElement {
    gpui_kit::div()
        .size(px(size))
        .flex_none()
        .rounded(px(size * 0.23))
        .bg(gpui_kit::rgba(0xfa2d55ff))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(
            IconName::Music,
            size * 0.6,
            gpui_kit::rgba(0xffffffff).into(),
        ))
        .into_any_element()
}

