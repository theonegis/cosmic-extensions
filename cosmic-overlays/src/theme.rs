// SPDX-License-Identifier: GPL-3.0-only
//! COSMIC theme values shared by the GTK clients. Never write preferences.
use gtk::{gio, glib, prelude::*};
use std::{cell::Cell, rc::Rc};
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

fn palette(css: &gtk::CssProvider, style: &str) {
    let group = group();
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(group == "Dark/v2");
    }
    let mut sheet = String::new();
    for (key, fallback) in [
        ("accent", "@theme_selected_bg_color"),
        ("success", "@theme_fg_color"),
        ("warning", "@theme_fg_color"),
    ] {
        let value = color(&setting(group, key), "base", fallback);
        sheet.push_str(&format!("@define-color cosmic_{key} {value};\n"));
    }
    sheet.push_str(style);
    css.load_from_string(&sheet);
}

pub fn install(app: &gtk::Application, style: &'static str) {
    let css = gtk::CssProvider::new();
    let pending = Rc::new(Cell::new(false));
    for group in ["Mode/v1", "Light/v2", "Dark/v2"] {
        let dir = gio::File::for_path(directory(group));
        let Ok(monitor) =
            dir.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        else {
            continue;
        };
        let css = css.clone();
        let pending = pending.clone();
        monitor.connect_changed(move |_, file, _, _| {
            if !matches!(
                file.basename().as_deref().and_then(|p| p.to_str()),
                Some("is_dark" | "accent" | "success" | "warning")
            ) || pending.replace(true)
            {
                return;
            }
            let pending = pending.clone();
            let css = css.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
                pending.set(false);
                palette(&css, style);
            });
        });
        app.connect_shutdown(move |_| {
            monitor.cancel();
        });
    }
    palette(&css, style);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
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
