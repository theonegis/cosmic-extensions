// SPDX-License-Identifier: GPL-3.0-only
use cosmic::desktop::fde;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

fn named_icon(name: &str, theme: &str) -> Option<PathBuf> {
    // A Wayland app_id is untrusted. It must never be interpreted as a path.
    if name.is_empty() || name.contains('/') || name.contains('\0') {
        return None;
    }
    freedesktop_icons::lookup(name)
        .with_theme(theme)
        .with_size(128)
        .find()
        .filter(|p| p.is_file())
}

fn entry_icon(value: &str, theme: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_owned());
    }
    named_icon(value, theme)
}

fn match_rank(entry: &fde::DesktopEntry, id: &str) -> Option<u8> {
    if id.is_empty() {
        return None;
    }
    let class = entry.startup_wm_class().unwrap_or_default();
    if entry.appid == id {
        Some(0)
    } else if class == id {
        Some(1)
    } else if entry.appid.eq_ignore_ascii_case(id) {
        Some(2)
    } else if class.eq_ignore_ascii_case(id) {
        Some(3)
    } else if entry
        .icon()
        .is_some_and(|i| !i.contains('/') && i.eq_ignore_ascii_case(id))
    {
        Some(4)
    } else {
        None
    }
}

fn resolve(
    raw: &str,
    theme: &str,
    entries: &[fde::DesktopEntry],
    locales: &[String],
) -> DesktopInfo {
    let id = raw.trim().strip_suffix(".desktop").unwrap_or(raw.trim());
    let entry = entries
        .iter()
        .filter_map(|e| match_rank(e, id).map(|rank| (rank, e)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, e)| e);
    // Explicit Icon= (including Unite's generated aliases) takes precedence.
    let icon = entry
        .and_then(|e| {
            e.icon()
                .and_then(|icon| entry_icon(icon, theme))
                .or_else(|| named_icon(&e.appid, theme))
        })
        .or_else(|| named_icon(id, theme))
        .or_else(|| named_icon(&id.to_ascii_lowercase(), theme))
        .or_else(|| named_icon("application-default", "Cosmic"))
        .or_else(|| named_icon("application-x-executable", "hicolor"));
    let name = entry
        .and_then(|e| e.name(locales))
        .map(|s| s.into_owned())
        .unwrap_or_else(|| id.rsplit('.').next().unwrap_or_default().to_owned());
    DesktopInfo { name, icon }
}

#[derive(Clone, Debug, Default)]
pub struct DesktopInfo {
    pub name: String,
    pub icon: Option<PathBuf>,
}

// One XDG scan per batch, not per window. Keep the first desktop file
// for each ID, including Hidden=true masks. NoDisplay is valid for windows.
pub fn lookup(ids: HashSet<String>, theme: &str) -> HashMap<String, DesktopInfo> {
    let locales = fde::get_languages_from_env();
    let mut seen = HashSet::new();
    let entries: Vec<_> = fde::Iter::new(fde::default_paths())
        .filter_map(|p| fde::DesktopEntry::from_path(p, Some(&locales)).ok())
        .filter(|e| seen.insert(e.appid.clone()) && !e.hidden())
        .collect();
    ids.into_iter()
        .map(|id| {
            let info = resolve(&id, theme, &entries, &locales);
            log::debug!("Resolved icon: {id:?} theme={theme:?} path={:?}", info.icon);
            (id, info)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(id: &str, class: &str, icon: &str) -> fde::DesktopEntry {
        fde::DesktopEntry::from_str::<String>(format!("/tmp/{id}.desktop"),
            &format!("[Desktop Entry]\nType=Application\nName=Test\nStartupWMClass={class}\nIcon={icon}\n"),None).unwrap()
    }
    #[test]
    fn matches_class_id_and_icon() {
        let e = entry("org.example.Writer", "WriterClass", "writer-icon");
        assert_eq!(match_rank(&e, "org.example.Writer"), Some(0));
        assert_eq!(match_rank(&e, "WriterClass"), Some(1));
        assert_eq!(match_rank(&e, "ORG.EXAMPLE.WRITER"), Some(2));
        assert_eq!(match_rank(&e, "writerclass"), Some(3));
        assert_eq!(match_rank(&e, "writer-icon"), Some(4));
        assert_eq!(match_rank(&e, ""), None);
    }
    #[test]
    fn paths_only_from_launchers() {
        let file = std::env::current_exe().unwrap();
        let value = file.to_str().unwrap();
        assert_eq!(named_icon(value, "hicolor"), None);
        assert_eq!(named_icon("../outside", "hicolor"), None);
        assert_eq!(entry_icon(value, "hicolor"), Some(file.clone()));
        assert_eq!(entry_icon("/", "hicolor"), None);
    }
    #[test]
    fn exact_id_beats_alias() {
        let file = std::env::current_exe().unwrap();
        let entries = [
            entry("Alias", "editor", "missing"),
            entry("editor", "other", file.to_str().unwrap()),
        ];
        assert_eq!(
            resolve("editor.desktop", "hicolor", &entries, &[]).icon,
            Some(file)
        );
    }
    #[test]
    #[ignore = "requires a local desktop; run with WORKSPACE_ICON_IDS and WORKSPACE_ICON_THEME"]
    fn audit() {
        let ids = std::fs::read_to_string(std::env::var("WORKSPACE_ICON_IDS").unwrap()).unwrap();
        let theme = std::env::var("WORKSPACE_ICON_THEME").unwrap();
        let found = lookup(ids.lines().map(str::to_owned).collect(), &theme);
        for id in ids.lines() {
            println!("ICON\t{id}\t{}", found[id].icon.as_ref().unwrap().display());
        }
    }
}
