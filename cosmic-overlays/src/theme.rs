// SPDX-License-Identifier: GPL-3.0-only
//! COSMIC theme values shared by the GTK clients. Never write preferences.
use gtk::{gio, glib, prelude::*};
use std::{cell::Cell, rc::Rc};
#[path = "palette.rs"]
mod colors;
use colors::directory;
pub use colors::{color, group, setting};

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
