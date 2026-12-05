//! DTK-flavoured application theme helpers.
//!
//! Colors always come from the active DTK palette (`cx.dtk_palette()`), so the
//! whole UI follows the system light/dark mode. Layout values are logical
//! pixels in the DTK normal size mode.

use dtk_gpui::theme::{ActiveDtkTheme, ColorType, DtkColor, Palette};
use gpui_kit::{App, Hsla};

pub const SIDEBAR_WIDTH: f32 = 216.;
/// Default height of the bottom player area. The user can drag the area's top
/// edge; the live value lives in `ClientConfig::player_height`.
pub const PLAYER_BAR_HEIGHT: f32 = crate::services::config::DEFAULT_PLAYER_HEIGHT;
pub const PAGE_PAD: f32 = 24.;
pub const PANEL_WIDTH: f32 = 320.;
pub const CONTENT_MAX_WIDTH: f32 = 1180.;
pub const LIST_ROW_HEIGHT: f32 = 40.;
pub const APP_FONT_SIZE: f32 = 14.;

pub fn palette(cx: &App) -> Palette {
    cx.dtk_palette().clone()
}

pub fn is_dark(cx: &App) -> bool {
    cx.dtk_is_dark()
}

pub fn color_type(cx: &App) -> ColorType {
    cx.dtk_color_type()
}

/// Primary text color.
pub fn text(p: &Palette) -> Hsla {
    p.text().to_hsla()
}

/// Title text (slightly stronger than body text in DTK).
pub fn title(p: &Palette) -> Hsla {
    p.text_title().to_hsla()
}

/// Secondary / hint text.
pub fn muted(p: &Palette) -> Hsla {
    p.text_tips().to_hsla()
}

/// Placeholder text for empty inputs.
pub fn placeholder(p: &Palette) -> Hsla {
    p.placeholder_text().to_hsla()
}

/// Accent color (DTK Highlight).
pub fn accent(p: &Palette) -> Hsla {
    p.highlight().to_hsla()
}

/// Text drawn on top of the accent color.
pub fn on_accent(p: &Palette) -> Hsla {
    p.highlighted_text().to_hsla()
}

pub fn warning(p: &Palette) -> Hsla {
    p.text_warning().to_hsla()
}

/// A translucent foreground overlay used for separators and hover washes.
pub fn overlay(p: &Palette, alpha: f64) -> Hsla {
    let text = p.text();
    DtkColor::rgba(
        text.r,
        text.g,
        text.b,
        (text.a * alpha).clamp(0.0, 1.0),
    )
    .to_hsla()
}

pub fn separator(p: &Palette) -> Hsla {
    p.frame_border().to_hsla()
}

pub fn card_background(p: &Palette) -> Hsla {
    p.base().to_hsla()
}

pub fn hover_background(p: &Palette) -> Hsla {
    if p.color_type.is_dark() {
        DtkColor::rgba(1.0, 1.0, 1.0, 0.06).to_hsla()
    } else {
        DtkColor::rgba(0.0, 0.0, 0.0, 0.05).to_hsla()
    }
}

pub fn selected_background(p: &Palette) -> Hsla {
    p.highlight().to_hsla()
}

pub fn selected_text(p: &Palette) -> Hsla {
    p.highlighted_text().to_hsla()
}

pub fn danger(p: &Palette) -> Hsla {
    p.text_warning().to_hsla()
}

/// Formats a duration as `m:ss` (or `h:mm:ss` when needed).
pub fn format_duration(duration: std::time::Duration) -> String {
    let total = duration.as_secs();
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn format_millis(millis: Option<i64>) -> String {
    match millis {
        Some(millis) if millis >= 0 => {
            format_duration(std::time::Duration::from_millis(millis as u64))
        }
        _ => "--:--".to_owned(),
    }
}

/// Formats a track count / total duration summary the way DTK lists do.
pub fn format_summary(tracks: usize, duration_ms: i64) -> String {
    let duration = std::time::Duration::from_millis(duration_ms.max(0) as u64);
    if crate::i18n::is_simplified_chinese() {
        format!("{tracks} 首歌曲 · {}", format_duration(duration))
    } else {
        let noun = if tracks == 1 { "song" } else { "songs" };
        format!("{tracks} {noun} · {}", format_duration(duration))
    }
}
