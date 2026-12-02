use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};
use rust_embed::RustEmbed;

/// Application assets (logo and a few legacy SVG glyphs) with the GPUI Kit
/// component assets as fallback.
#[derive(RustEmbed)]
#[folder = "assets"]
#[include = "icons/*.svg"]
pub struct AppAssets;

impl AppAssets {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AppAssets {
    fn default() -> Self {
        Self::new()
    }
}

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }
        if let Some(file) = Self::get(path) {
            return Ok(Some(file.data));
        }
        // The component default bundle only ships form-control icons; the
        // transport glyphs used by the player come from the full Lucide
        // catalog, so use `AllAssets` as the fallback.
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter_map(|item| item.starts_with(path).then(|| item.into()))
            .chain(gpui_kit::assets::AllAssets.list(path)?)
            .collect())
    }
}
