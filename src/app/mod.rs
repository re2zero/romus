//! Application root: DTK window shell and page routing.

pub mod pages;
pub mod shell;
pub mod system_theme;

use dtk_gpui::theme::ColorType;
use dtk_gpui::widgets::WindowFrame;
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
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
