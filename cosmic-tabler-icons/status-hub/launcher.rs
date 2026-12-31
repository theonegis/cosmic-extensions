// SPDX-License-Identifier: GPL-3.0-only
use super::{Built, icon, raster};
use crate::core::model::TrayItem;

fn key(value: &str) -> Option<String> {
    let value = value.trim().trim_end_matches(".desktop");
    (!value.is_empty()
        && value.len() <= 128
        && !value.starts_with('.')
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || " _.-+".contains(c)))
    .then(|| value.to_ascii_lowercase())
}

fn input_method(id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    [
        "fcitx",
        "org.fcitx",
        "wowtype",
        "rime",
        "ibus",
        "org.freedesktop.ibus",
    ]
    .iter()
    .any(|prefix| id.starts_with(prefix))
}

pub(super) fn primary(item: &TrayItem, size: u16) -> Option<Built> {
    // Never replace live input-method modes. Overlays use the upstream path.
    if input_method(&item.id) || input_method(&item.icon.icon_name) {
        return None;
    }
    let root = std::env::current_exe()
        .ok()?
        .parent()?
        .join("launcher-icons");
    let tooltip = item.tooltip.as_ref().map_or("", |t| t.title.as_str());
    // Electron reuses chrome_status_icon_N for unrelated applications.
    let stem = item
        .id
        .rsplit_once("_status_icon_")
        .map_or("", |(name, _)| {
            if name.eq_ignore_ascii_case("chrome") {
                ""
            } else {
                name
            }
        });
    [
        item.id.as_str(),
        &item.title,
        tooltip,
        stem,
        &item.icon.icon_name,
    ]
    .into_iter()
    .filter_map(key)
    .find_map(|key| {
        let path = root.join(format!("{key}.png"));
        let image = raster::prepare(raster::load(&path, size)?, size)?;
        Some(Built {
            handle: icon::from_raster_pixels(image.width, image.height, image.bytes),
            source: format!("launcher {key}"),
            fallback: false,
            paint: "launcher",
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names_only() {
        for s in ["", ".", "..", "/tmp/test", "../test", "a\\b", "a\0b"] {
            assert!(key(s).is_none());
        }
        assert_eq!(key("ChatGPT.desktop").as_deref(), Some("chatgpt"));
    }

    #[test]
    fn leave_input_modes_alone() {
        for id in [
            "Fcitx",
            "fcitx5",
            "org.fcitx.Fcitx5",
            "WowType",
            "rime",
            "ibus",
        ] {
            assert!(input_method(id));
        }
        assert!(!input_method("FlClash"));
    }
}
