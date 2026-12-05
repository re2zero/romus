use anyhow::{Context, Result, bail};
use gpui_kit::SharedString;
use serde::Deserialize;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::i18n::LanguagePreference;
use crate::services::online::Quality;

const DEFAULT_CONFIG: &str = include_str!("../../config.toml.example");

/// Default height of the bottom player area.
pub const DEFAULT_PLAYER_HEIGHT: f32 = 110.0;

/// Player height bounds shared by the config and the drag handle.
pub const MIN_PLAYER_HEIGHT: f32 = 100.0;
pub const MAX_PLAYER_HEIGHT: f32 = 160.0;

fn default_player_height() -> f32 {
    DEFAULT_PLAYER_HEIGHT
}

fn default_player_background() -> bool {
    true
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClientConfig {
    pub language: LanguagePreference,
    pub theme: ThemePreference,
    /// Visual style of the main and floating player areas.
    pub player_theme: PlayerTheme,
    /// Whether themed player areas paint their decorative stage background.
    #[serde(default = "default_player_background")]
    pub player_background: bool,
    /// Optional accent override for player controls, VU meters and artwork.
    pub player_accent: PlayerAccent,
    /// Height of the bottom player area in logical pixels.
    #[serde(default = "default_player_height")]
    pub player_height: f32,
    pub online: OnlineConfig,
    pub playback: PlaybackConfig,
    pub window: WindowConfig,
    pub mini_player: MiniPlayerConfig,
    pub logging: LoggingConfig,
    pub fonts: FontsConfig,
    /// Kept for backwards compatibility with configs written before the DTK
    /// window shell: the title bar is now always drawn in-app.
    pub linux: LinuxConfig,
}

/// Color scheme used for the DTK palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    Auto,
    Light,
    Dark,
}

impl ThemePreference {
    pub const fn config_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Visual style of the player area. `Classic` keeps the compact DTK bar; the
/// other variants replace the whole bottom area with a themed stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerTheme {
    Classic,
    Ink,
    #[default]
    Cyber,
    Dj,
    Vapor,
}

impl PlayerTheme {
    pub const ALL: [Self; 5] = [Self::Classic, Self::Ink, Self::Cyber, Self::Dj, Self::Vapor];

    pub const fn config_value(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Ink => "ink",
            Self::Cyber => "cyber",
            Self::Dj => "dj",
            Self::Vapor => "vapor",
        }
    }

    pub const fn is_themed(self) -> bool {
        !matches!(self, Self::Classic)
    }
}

/// Accent palette for the player controls, VU meters and progress artwork.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerAccent {
    /// Keep the accent baked into the selected player theme.
    #[default]
    Default,
    Blue,
    Cyan,
    Magenta,
    Amber,
    Green,
    Rose,
}

impl PlayerAccent {
    pub const ALL: [Self; 7] = [
        Self::Default,
        Self::Blue,
        Self::Cyan,
        Self::Magenta,
        Self::Amber,
        Self::Green,
        Self::Rose,
    ];

    pub const fn config_value(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Blue => "blue",
            Self::Cyan => "cyan",
            Self::Magenta => "magenta",
            Self::Amber => "amber",
            Self::Green => "green",
            Self::Rose => "rose",
        }
    }

    /// `0xRRGGBB`, or `None` to keep the theme's own accent.
    pub const fn rgb(self) -> Option<u32> {
        match self {
            Self::Default => None,
            Self::Blue => Some(0x4a90d9),
            Self::Cyan => Some(0x22c7e6),
            Self::Magenta => Some(0xe94fd0),
            Self::Amber => Some(0xff9a2f),
            Self::Green => Some(0x51c27a),
            Self::Rose => Some(0xe0556f),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OnlineConfig {
    /// Hide NetEase tracks that need a membership the current account lacks.
    pub hide_unplayable_vip: bool,
    /// Requested stream quality for NetEase playback.
    pub quality: Quality,
}

impl Default for OnlineConfig {
    fn default() -> Self {
        Self {
            hide_unplayable_vip: true,
            quality: Quality::Exhigh,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlaybackConfig {
    /// Restore the last queue and position when Romus starts.
    pub resume_session: bool,
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        Self {
            resume_session: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MiniPlayerConfig {
    /// Keep the floating player above other windows.
    pub pinned: bool,
    /// Background opacity of the floating player, from 0.4 to 1.0.
    pub opacity: f32,
    /// Last floating-player position in logical pixels.
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for MiniPlayerConfig {
    fn default() -> Self {
        Self {
            pinned: true,
            opacity: 0.7,
            x: None,
            y: None,
        }
    }
}

/// Last main-window geometry, in logical pixels.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub maximized: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LinuxConfig {
    pub titlebar: LinuxTitlebar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxTitlebar {
    #[default]
    Inline,
    Hidden,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct FontsConfig {
    pub font_family: Option<SharedString>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LoggingConfig {
    pub directory: PathBuf,
    pub filter: String,
    pub max_file_size_bytes: u64,
    pub retained_files: usize,
    pub console: bool,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            directory: PathBuf::from("~/.local/state/romus/logs"),
            filter: "info,gpui_kit::window=off,wgpu=error,blade_graphics=error,naga=error,zbus=error,sum_tree=error,tracing::span=error,romus=debug".to_owned(),
            max_file_size_bytes: 10 * 1024 * 1024,
            retained_files: 7,
            console: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoadedClientConfig {
    pub path: PathBuf,
    pub config: ClientConfig,
}

impl LoadedClientConfig {
    pub fn load_default() -> Result<Self> {
        Self::load_or_create(default_config_path()?)
    }

    pub fn load_or_create(path: PathBuf) -> Result<Self> {
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                create_default_config(&path)?;
                fs::read_to_string(&path)
                    .with_context(|| format!("failed to read client config {}", path.display()))?
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to read client config {}", path.display()));
            }
        };
        let mut config: ClientConfig = toml::from_str(&contents)
            .with_context(|| format!("invalid client config {}", path.display()))?;
        // Older builds allowed a wider range; clamp instead of refusing to
        // start when an existing config is outside the new bounds.
        if config.player_height.is_finite() {
            config.player_height = config
                .player_height
                .clamp(MIN_PLAYER_HEIGHT, MAX_PLAYER_HEIGHT);
        }
        config.validate()?;
        Ok(Self { path, config })
    }

    pub fn log_directory(&self) -> Result<PathBuf> {
        let directory = expand_home(&self.config.logging.directory)?;
        if directory.is_absolute() {
            return Ok(directory);
        }
        let parent = self
            .path
            .parent()
            .context("client config path has no parent directory")?;
        Ok(parent.join(directory))
    }

    /// Persists a language choice without rewriting the rest of the file, so
    /// comments and user formatting survive a toggle.
    pub fn save_language(&self, preference: LanguagePreference) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        document["language"] = toml_edit::value(preference.config_value());
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the color-scheme choice without rewriting the rest of the file.
    pub fn save_theme(&self, preference: ThemePreference) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        document["theme"] = toml_edit::value(preference.config_value());
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the player-area style without rewriting the rest of the file.
    pub fn save_player_theme(&self, theme: PlayerTheme) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        document["player_theme"] = toml_edit::value(theme.config_value());
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the dragged player-area height without rewriting the rest of
    /// the file.
    pub fn save_player_height(&self, height: f32) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        document["player_height"] = toml_edit::value(f64::from(height.round()));
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists whether the themed player paints its decorative background.
    pub fn save_player_background(&self, enabled: bool) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        document["player_background"] = toml_edit::value(enabled);
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the player accent override.
    pub fn save_player_accent(&self, accent: PlayerAccent) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        document["player_accent"] = toml_edit::value(accent.config_value());
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the online-music preferences, creating the `[online]` table in
    /// configs written before the section existed.
    pub fn save_online_preferences(&self, hide_unplayable_vip: bool) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        let table = document.as_table_mut();
        let online = table
            .entry("online")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        let online = online.as_table_mut().with_context(|| {
            format!(
                "online must be a table in client config {}",
                self.path.display()
            )
        })?;
        online["hide_unplayable_vip"] = toml_edit::value(hide_unplayable_vip);
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    pub fn hide_unplayable_vip(&self) -> bool {
        self.config.online.hide_unplayable_vip
    }

    /// Persists the NetEase stream quality choice.
    pub fn save_online_quality(&self, quality: Quality) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        let table = document.as_table_mut();
        let online = table
            .entry("online")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        let online = online.as_table_mut().with_context(|| {
            format!(
                "online must be a table in client config {}",
                self.path.display()
            )
        })?;
        online["quality"] = toml_edit::value(quality.level());
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists whether startup should restore the previous playback session.
    pub fn save_playback_preferences(&self, resume_session: bool) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        let table = document.as_table_mut();
        let playback = table
            .entry("playback")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        let playback = playback.as_table_mut().with_context(|| {
            format!(
                "playback must be a table in client config {}",
                self.path.display()
            )
        })?;
        playback["resume_session"] = toml_edit::value(resume_session);
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the floating player preferences, creating the `[mini_player]`
    /// table in configs written before the section existed.
    pub fn save_mini_player_preferences(&self, pinned: bool, opacity: f32) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        let table = document.as_table_mut();
        let mini_player = table
            .entry("mini_player")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        let mini_player = mini_player.as_table_mut().with_context(|| {
            format!(
                "mini_player must be a table in client config {}",
                self.path.display()
            )
        })?;
        mini_player["pinned"] = toml_edit::value(pinned);
        mini_player["opacity"] = toml_edit::value(f64::from(opacity.clamp(0.4, 1.0)));
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))
    }

    /// Persists the main window geometry, creating the `[window]` table when
    /// it does not exist yet.
    pub fn save_window_bounds(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        maximized: bool,
    ) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        let table = document.as_table_mut();
        let window = table
            .entry("window")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        let window = window.as_table_mut().with_context(|| {
            format!(
                "window must be a table in client config {}",
                self.path.display()
            )
        })?;
        window["x"] = toml_edit::value(f64::from(x));
        window["y"] = toml_edit::value(f64::from(y));
        window["width"] = toml_edit::value(f64::from(width));
        window["height"] = toml_edit::value(f64::from(height));
        window["maximized"] = toml_edit::value(maximized);
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))?;
        // Keep the in-memory config in step with the file so reopening a
        // window in this session uses the geometry just stored.
        self.config.window = WindowConfig {
            x: Some(x),
            y: Some(y),
            width: Some(width),
            height: Some(height),
            maximized,
        };
        Ok(())
    }

    /// Persists the floating player position, creating the `[mini_player]`
    /// table when it does not exist yet.
    pub fn save_mini_player_position(&mut self, x: f32, y: f32) -> Result<()> {
        let contents = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read client config {}", self.path.display()))?;
        let mut document = contents
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("invalid client config {}", self.path.display()))?;
        let table = document.as_table_mut();
        let mini_player = table
            .entry("mini_player")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        let mini_player = mini_player.as_table_mut().with_context(|| {
            format!(
                "mini_player must be a table in client config {}",
                self.path.display()
            )
        })?;
        mini_player["x"] = toml_edit::value(f64::from(x));
        mini_player["y"] = toml_edit::value(f64::from(y));
        crate::utils::atomic_write(&self.path, document.to_string().as_bytes())
            .with_context(|| format!("failed to save client config {}", self.path.display()))?;
        self.config.mini_player.x = Some(x);
        self.config.mini_player.y = Some(y);
        Ok(())
    }
}

impl gpui_kit::Global for LoadedClientConfig {}

impl ClientConfig {
    fn validate(&self) -> Result<()> {
        if self.logging.directory.as_os_str().is_empty() {
            bail!("logging.directory must not be empty");
        }
        if self.logging.filter.trim().is_empty() {
            bail!("logging.filter must not be empty");
        }
        if self.logging.max_file_size_bytes == 0 {
            bail!("logging.max_file_size_bytes must be greater than zero");
        }
        if self.logging.retained_files == 0 {
            bail!("logging.retained_files must be greater than zero");
        }
        if !(0.0..=1.0).contains(&self.mini_player.opacity) {
            bail!("mini_player.opacity must be between 0 and 1");
        }
        if !self.player_height.is_finite()
            || !(MIN_PLAYER_HEIGHT..=MAX_PLAYER_HEIGHT).contains(&self.player_height)
        {
            bail!(
                "player_height must be between {MIN_PLAYER_HEIGHT} and {MAX_PLAYER_HEIGHT}"
            );
        }
        if let Some(width) = self.window.width
            && (!width.is_finite() || width <= 0.0)
        {
            bail!("window.width must be greater than zero");
        }
        if let Some(height) = self.window.height
            && (!height.is_finite() || height <= 0.0)
        {
            bail!("window.height must be greater than zero");
        }
        Ok(())
    }
}

pub fn default_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context("unable to determine the user's home directory")?;
    Ok(home.join(".config/romus/config.toml"))
}

fn create_default_config(path: &Path) -> Result<()> {
    let parent = path
        .parent()
        .context("client config path has no parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("failed to create config directory {}", parent.display()))?;
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file
            .write_all(DEFAULT_CONFIG.as_bytes())
            .with_context(|| format!("failed to write default client config {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => {
            Err(error).with_context(|| format!("failed to create client config {}", path.display()))
        }
    }
}

fn expand_home(path: &Path) -> Result<PathBuf> {
    let mut components = path.components();
    let Some(first) = components.next() else {
        return Ok(path.to_owned());
    };
    if first.as_os_str() != OsStr::new("~") {
        return Ok(path.to_owned());
    }
    let home = dirs::home_dir().context("unable to determine the user's home directory")?;
    Ok(home.join(components.as_path()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_player_height_uses_default() {
        // Configs written before the resizable bar must keep loading.
        let config: ClientConfig = toml::from_str("language = \"auto\"\n").unwrap();
        assert_eq!(config.player_height, DEFAULT_PLAYER_HEIGHT);
        assert!(config.player_background);
        assert_eq!(config.player_accent, PlayerAccent::Default);
    }

    #[test]
    fn player_appearance_config_round_trips() {
        let config: ClientConfig = toml::from_str(
            "player_background = false\nplayer_accent = \"magenta\"\n",
        )
        .unwrap();
        assert!(!config.player_background);
        assert_eq!(config.player_accent, PlayerAccent::Magenta);
        assert_eq!(config.player_accent.rgb(), Some(0xe94fd0));
    }

    #[test]
    fn player_height_is_validated() {
        let mut config: ClientConfig = toml::from_str(DEFAULT_CONFIG).unwrap();
        config.player_height = 99.0;
        assert!(config.validate().is_err());
        config.player_height = 160.0;
        assert!(config.validate().is_ok());
        config.player_height = 161.0;
        assert!(config.validate().is_err());
    }
}
