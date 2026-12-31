// SPDX-License-Identifier: GPL-3.0-only
use crate::rules::Rule;
use gio_unix::DesktopAppInfo;
use gtk::{gio, glib, prelude::*};

pub struct Item {
    pub id: String,
    pub title: String,
    pub icon: gio::Icon,
    pub default: Rule,
    pub shortcut: Option<&'static str>,
    search: String,
}

impl Item {
    fn panel(
        namespace: &str,
        title: &str,
        icon: &str,
        opacity: u8,
        shortcut: &'static str,
        keywords: &str,
    ) -> Self {
        let id = format!("layer:{namespace}");
        Self {
            search: glib::casefold(format!(
                "{title} {id} {keywords} {shortcut} {} 浮层",
                shortcut.replace(' ', "")
            ))
            .to_string(),
            id,
            title: title.into(),
            icon: gio::ThemedIcon::new(icon).upcast(),
            default: Rule::new(Some(opacity), vec![]),
            shortcut: Some(shortcut),
        }
    }

    fn app(app: gio::AppInfo) -> Option<Self> {
        let id = app.id()?;
        if !app.should_show() {
            return None;
        }
        let desktop = app.downcast_ref::<DesktopAppInfo>()?;
        if desktop.boolean("Terminal") {
            return None;
        }
        let id = id.strip_suffix(".desktop").unwrap_or(&id).to_owned();
        let wm = desktop
            .startup_wm_class()
            .filter(|s| !s.is_empty() && s.to_lowercase() != id.to_lowercase());
        let title = app.name().to_string();
        let search = glib::casefold(format!("{title} {id}")).to_string();
        let aliases = wm.into_iter().map(|s| s.to_string()).collect();
        let icon = app
            .icon()
            .unwrap_or_else(|| gio::ThemedIcon::new("application-x-executable").upcast());
        Some(Self {
            id,
            title,
            icon,
            default: Rule::new(None, aliases),
            shortcut: None,
            search,
        })
    }

    pub fn matches(&self, query: &str, rule: &Rule) -> bool {
        self.search.contains(query)
            || rule
                .aliases
                .iter()
                .any(|s| glib::casefold(s).contains(query))
    }
}

pub fn applications() -> Vec<Item> {
    let mut items = vec![
        Item::panel(
            "cosmic-search-light",
            "COSMIC Search Light",
            "system-search-symbolic",
            64,
            "Alt + Space",
            "搜索 搜索框 聚焦",
        ),
        Item::panel(
            "cosmic-switcher",
            "COSMIC Switcher",
            "focus-windows-symbolic",
            88,
            "Alt + Tab 和 Super + Tab",
            "切换器 窗口预览 应用切换",
        ),
        Item::panel(
            "cosmic-app-grid",
            "应用程序",
            "view-app-grid-symbolic",
            64,
            "Super + Space",
            "Launcher 网格",
        ),
    ];
    let offset = items.len();
    items.extend(gio::AppInfo::all().into_iter().filter_map(Item::app));
    items[offset..].sort_by_cached_key(|x| glib::CollationKey::from(&x.title));
    items
}
