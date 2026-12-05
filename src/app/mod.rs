//! Application root: DTK window shell and page routing.

pub mod mini_player;
pub mod pages;
pub mod player_area;
pub mod shell;
pub mod system_theme;

use dtk_gpui::theme::ColorType;
use dtk_gpui::widgets::WindowFrame;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Pixels,
    Render, SharedString, Size, Styled, TitlebarOptions, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, point, px, size,
};

use crate::services::config::{LoadedClientConfig, ThemePreference};
use shell::Shell;

const DEFAULT_WINDOW_WIDTH: f32 = 1280.;
const DEFAULT_WINDOW_HEIGHT: f32 = 800.;
const MIN_WINDOW_WIDTH: f32 = 900.;
const MIN_WINDOW_HEIGHT: f32 = 600.;

/// Color scheme selection, persisted in the client config.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

impl ThemeMode {
    pub fn from_preference(preference: ThemePreference) -> Self {
        match preference {
            ThemePreference::Light => Self::Light,
            ThemePreference::Dark => Self::Dark,
            ThemePreference::Auto => Self::System,
        }
    }

    pub fn preference(self) -> ThemePreference {
        match self {
            Self::Light => ThemePreference::Light,
            Self::Dark => ThemePreference::Dark,
            Self::System => ThemePreference::Auto,
        }
    }

    pub fn color_type(self) -> ColorType {
        match self {
            Self::Light => ColorType::Light,
            Self::Dark => ColorType::Dark,
            Self::System => {
                if system_theme::prefers_dark() {
                    ColorType::Dark
                } else {
                    ColorType::Light
                }
            }
        }
    }
}

pub struct MusicApp {
    shell: Entity<Shell>,
}

impl MusicApp {
    pub fn new(window: &mut Window, theme_mode: ThemeMode, cx: &mut Context<Self>) -> Self {
        let shell = cx.new(|cx| Shell::new(window, theme_mode, cx));
        shell.update(cx, |shell, cx| shell.attach_window(window, cx));
        Self { shell }
    }

    /// Wraps a shell that outlived its previous window, as happens when the
    /// mini player hands control back to the main window.
    pub fn from_shell(shell: Entity<Shell>) -> Self {
        Self { shell }
    }
}

/// Window options shared by the startup window and the window restored from
/// the mini player.
pub fn main_window_options(window_bounds: WindowBounds) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(window_bounds),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from("Romus")),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        // The DTK window shell draws its own title bar; the surface must be
        // transparent so the rounded corners are not filled by an opaque
        // client background.
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("romus".to_owned()),
        window_min_size: Some(size(px(900.), px(600.))),
        ..Default::default()
    }
}

/// Window bounds for a fresh start: the last saved geometry when it still
/// lands on a connected display, otherwise centered on the primary display.
pub fn restored_main_window_bounds(config: &LoadedClientConfig, cx: &App) -> WindowBounds {
    let saved = &config.config.window;
    let (Some(x), Some(y)) = (saved.x, saved.y) else {
        return WindowBounds::Windowed(centered_bounds(default_window_size(), cx));
    };
    let window_size = size(
        px(saved.width.unwrap_or(DEFAULT_WINDOW_WIDTH).max(MIN_WINDOW_WIDTH)),
        px(saved
            .height
            .unwrap_or(DEFAULT_WINDOW_HEIGHT)
            .max(MIN_WINDOW_HEIGHT)),
    );
    let candidate = Bounds {
        origin: point(px(x), px(y)),
        size: window_size,
    };
    let candidate = if on_some_display(candidate, cx) {
        candidate
    } else {
        centered_bounds(window_size, cx)
    };
    if saved.maximized {
        WindowBounds::Maximized(candidate)
    } else {
        WindowBounds::Windowed(candidate)
    }
}

fn default_window_size() -> Size<Pixels> {
    size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT))
}

fn centered_bounds(window_size: Size<Pixels>, cx: &App) -> Bounds<Pixels> {
    let Some(display) = cx.primary_display() else {
        return Bounds::centered(None, window_size, cx);
    };
    let visible = display.visible_bounds();
    Bounds {
        origin: point(
            visible.origin.x + (visible.size.width - window_size.width) / 2.,
            visible.origin.y + (visible.size.height - window_size.height) / 2.,
        ),
        size: window_size,
    }
}

/// Whether a window's title bar area is still reachable on a connected display.
fn on_some_display(bounds: Bounds<Pixels>, cx: &App) -> bool {
    cx.displays().iter().any(|display| {
        let visible = display.visible_bounds();
        let left = bounds.origin.x.as_f32();
        let top = bounds.origin.y.as_f32();
        let right = left + bounds.size.width.as_f32();
        let bottom = top + bounds.size.height.as_f32();
        let visible_left = visible.origin.x.as_f32();
        let visible_top = visible.origin.y.as_f32();
        let visible_right = visible_left + visible.size.width.as_f32();
        let visible_bottom = visible_top + visible.size.height.as_f32();
        // Require a usable strip of the title bar to remain on screen.
        right > visible_left + 80.
            && left < visible_right - 80.
            && bottom > visible_top + 40.
            && top < visible_bottom - 40.
    })
}

/// Opens a main window around an existing shell, reusing all page and playback
/// state instead of constructing a new application.
pub fn open_main_window(
    shell: Entity<Shell>,
    window_bounds: WindowBounds,
    cx: &mut App,
) -> anyhow::Result<AnyWindowHandle> {
    let handle = cx.open_window(main_window_options(window_bounds), move |window, cx| {
        window.set_window_title("Romus");
        shell.update(cx, |shell, cx| shell.attach_window(window, cx));
        cx.new(|_| MusicApp::from_shell(shell))
    })?;
    if let WindowBounds::Windowed(bounds) = window_bounds
        && let Ok(scale_factor) = handle.update(cx, |_, window, _| window.scale_factor())
    {
        crate::platform::ensure_window_origin("Romus", bounds, scale_factor);
    }
    Ok(handle.into())
}

impl Render for MusicApp {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // DMainWindow equivalent: the DTK frame owns the rounded corners,
        // border and title bar; its child is the application layout.
        WindowFrame::new(
            "romus-window",
            gpui_kit::div().size_full().child(self.shell.clone()),
        )
        .top_level()
    }
}
