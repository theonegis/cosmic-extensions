// SPDX-License-Identifier: GPL-3.0-only
//! COSMIC theme values shared by the login and desktop clients. Never write preferences.
use super::glib;
use std::{fs, path::PathBuf};

pub fn directory(group: &str) -> PathBuf {
    glib::user_config_dir()
        .join("cosmic")
        .join(format!("com.system76.CosmicTheme.{group}"))
}

pub fn setting(group: &str, key: &str) -> String {
    let system =
        PathBuf::from("/usr/share/cosmic").join(format!("com.system76.CosmicTheme.{group}"));
    [directory(group), system]
        .into_iter()
        .find_map(|dir| fs::read_to_string(dir.join(key)).ok())
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub fn group() -> &'static str {
    if setting("Mode/v1", "is_dark") == "true" {
        "Dark/v2"
    } else {
        "Light/v2"
    }
}

// Read only top-level fields. A surface's nested component has its own base/on.
pub fn color(source: &str, key: &str, fallback: &str) -> String {
    let Ok(values) = ron::from_str::<serde_json::Value>(source) else {
        return fallback.into();
    };
    values[key]
        .as_str()
        .filter(|s| {
            matches!(s.len(), 7 | 9)
                && s.starts_with('#')
                && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
        })
        .unwrap_or(fallback)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cosmic_palette() {
        let surface = r##"(base: "#80aBBc", component: (on: "#FFFFFF"), on: "#010203CC",)"##;
        assert_eq!(color(surface, "base", "fallback"), "#80aBBc");
        assert_eq!(color(surface, "on", "fallback"), "#010203CC");
        for bad in [
            "",
            "(base:",
            r##"(base: "#123456;")"##,
            r##"(base: "#abcdefgg")"##,
            "(base: 1)",
        ] {
            assert_eq!(color(bad, "base", "@theme_fg_color"), "@theme_fg_color");
        }
    }
}
