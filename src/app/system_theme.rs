//! System light/dark preference detection (DDE → freedesktop → GTK).

use std::process::Command;

fn dconfig(app: &str, resource: &str, key: &str) -> Option<String> {
    let out = Command::new("dde-dconfig")
        .args(["get", "-a", app, "-r", resource, "-k", key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('"')
            .to_string(),
    )
}

fn gsettings(schema: &str, key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('\'')
            .to_string(),
    )
}

/// Whether the system currently prefers a dark appearance.
pub fn prefers_dark() -> bool {
    if let Some(theme) = dconfig(
        "org.deepin.dde.appearance",
        "org.deepin.dde.appearance",
        "Global_Theme",
    ) {
        let theme = theme.to_ascii_lowercase();
        if theme.contains("dark") {
            return true;
        }
        if theme.contains("light") {
            return false;
        }
    }
    if let Some(scheme) = gsettings("org.gnome.desktop.interface", "color-scheme") {
        let scheme = scheme.to_ascii_lowercase();
        if scheme.contains("prefer-dark") {
            return true;
        }
        if scheme.contains("default") || scheme.contains("prefer-light") {
            return false;
        }
    }
    if let Some(theme) = gsettings("org.gnome.desktop.interface", "gtk-theme")
        && theme.to_ascii_lowercase().contains("dark")
    {
        return true;
    }
    std::env::var("GTK_THEME")
        .map(|theme| theme.to_ascii_lowercase().contains("dark"))
        .unwrap_or(false)
}
