//! Application root: DTK window shell and page routing.

pub mod mini_player;
pub mod pages;
pub mod shell;
pub mod system_theme;

use dtk_gpui::theme::ColorType;
use dtk_gpui::widgets::WindowFrame;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};

use crate::services::config::ThemePreference;
use shell::Shell;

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

/// Opens a main window around an existing shell, reusing all page and playback
/// state instead of constructing a new application.
pub fn open_main_window(
    shell: Entity<Shell>,
    window_bounds: WindowBounds,
    cx: &mut App,
) -> anyhow::Result<AnyWindowHandle> {
    let handle = cx.open_window(main_window_options(window_bounds), move |window, cx| {
        window.set_window_title("Romus");
        cx.new(|_| MusicApp::from_shell(shell))
    })?;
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
