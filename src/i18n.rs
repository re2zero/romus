//! Runtime UI language selection.
//!
//! The desktop UI ships with English and Simplified Chinese. The configured
//! preference may be `auto`, in which case the POSIX locale variables decide.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    English = 0,
    SimplifiedChinese = 1,
}

impl Language {
    pub const fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::SimplifiedChinese => "简体中文",
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::English => Self::SimplifiedChinese,
            Self::SimplifiedChinese => Self::English,
        }
    }
}

/// Value stored in `config.toml`. `Auto` follows `LANGUAGE`/`LC_ALL`/`LANG`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum LanguagePreference {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "en", alias = "english")]
    English,
    #[serde(rename = "zh-CN", alias = "zh_CN", alias = "zh", alias = "chinese")]
    SimplifiedChinese,
}

impl LanguagePreference {
    pub const fn config_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::English => "en",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    pub fn resolve(self) -> Language {
        match self {
            Self::Auto => detect_system_language(),
            Self::English => Language::English,
            Self::SimplifiedChinese => Language::SimplifiedChinese,
        }
    }

    pub const fn from_language(language: Language) -> Self {
        match language {
            Language::English => Self::English,
            Language::SimplifiedChinese => Self::SimplifiedChinese,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Language::English as u8);

pub fn language() -> Language {
    match CURRENT.load(Ordering::Acquire) {
        1 => Language::SimplifiedChinese,
        _ => Language::English,
    }
}

pub fn set_language(language: Language) {
    CURRENT.store(language as u8, Ordering::Release);
    // gpui-kit component and dtk-gpui share one rust-i18n locale, so built-in
    // DTK/gpui-kit strings follow the app language too.
    dtk_gpui::widgets::i18n::set_locale(language.code());
}

pub fn is_simplified_chinese() -> bool {
    language() == Language::SimplifiedChinese
}

/// Returns the first argument for English and the second for Simplified Chinese.
pub fn tr(english: &'static str, chinese: &'static str) -> &'static str {
    match language() {
        Language::English => english,
        Language::SimplifiedChinese => chinese,
    }
}

fn detect_system_language() -> Language {
    for name in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        if let Some(language) = language_from_locale(&value) {
            return language;
        }
    }
    Language::English
}

/// Maps a POSIX locale list such as `zh_CN.UTF-8` or `zh_CN:zh` to a UI
/// language. Returns `None` for unset/C/POSIX-style values so the caller can
/// try the next locale variable.
fn language_from_locale(value: &str) -> Option<Language> {
    for candidate in value.split(':') {
        let normalized = candidate.trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized == "c" || normalized == "posix" {
            continue;
        }
        return if normalized.starts_with("zh") {
            Some(Language::SimplifiedChinese)
        } else {
            Some(Language::English)
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_and_labels_round_trip() {
        assert_eq!(Language::English.code(), "en");
        assert_eq!(Language::SimplifiedChinese.code(), "zh-CN");
        assert_eq!(Language::English.toggle().label(), "简体中文");
        assert_eq!(
            LanguagePreference::from_language(Language::SimplifiedChinese).config_value(),
            "zh-CN"
        );
    }

    #[test]
    fn locale_names_map_to_languages() {
        assert_eq!(
            language_from_locale("zh_CN.UTF-8"),
            Some(Language::SimplifiedChinese)
        );
        assert_eq!(
            language_from_locale("zh-Hans-CN"),
            Some(Language::SimplifiedChinese)
        );
        assert_eq!(
            language_from_locale("zh_CN:zh"),
            Some(Language::SimplifiedChinese)
        );
        assert_eq!(language_from_locale("en_US.UTF-8"), Some(Language::English));
        assert_eq!(language_from_locale("C"), None);
        assert_eq!(language_from_locale("POSIX"), None);
        assert_eq!(language_from_locale(""), None);
        assert_eq!(language_from_locale("fr_FR:zh_CN"), Some(Language::English));
    }
}
