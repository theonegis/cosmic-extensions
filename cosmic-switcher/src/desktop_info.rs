// SPDX-License-Identifier: GPL-3.0-only
use cosmic::desktop::fde;
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct DesktopInfo {
    pub name: String,
    pub icon: Option<PathBuf>,
}

fn resolve(app_id: &str) -> DesktopInfo {
    let locales = fde::get_languages_from_env();
    let entry = fde::Iter::new(fde::default_paths())
        .filter_map(|path| fde::DesktopEntry::from_path(path, Some(&locales)).ok())
        .find(|de| {
            de.appid.eq_ignore_ascii_case(app_id)
                || de
                    .startup_wm_class()
                    .is_some_and(|class| class.eq_ignore_ascii_case(app_id))
        });
    let icon_name = entry.as_ref().and_then(|de| de.icon()).unwrap_or(app_id);
    let path = PathBuf::from(icon_name);
    let icon = if path.is_absolute() && path.is_file() {
        Some(path)
    } else {
        freedesktop_icons::lookup(icon_name)
            .with_size(128)
            .with_cache()
            .find()
    };
    let name = entry
        .as_ref()
        .and_then(|de| de.name(&locales))
        .map(|s| s.into_owned())
        .unwrap_or_else(|| app_id.rsplit('.').next().unwrap_or_default().to_owned());
    DesktopInfo { name, icon }
}

pub async fn lookup(app_id: String) -> DesktopInfo {
    tokio::task::spawn_blocking(move || resolve(&app_id))
        .await
        .unwrap_or_default()
}
