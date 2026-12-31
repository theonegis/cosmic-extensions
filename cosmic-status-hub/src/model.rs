// SPDX-License-Identifier: GPL-3.0-only
use cosmic::widget::icon;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Key {
    pub id: String,
    pub dup: usize,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub address: String,
    pub key: Key,
    pub title: String,
    pub menu: Option<String>,
    pub menu_only: bool,
    pub passive: bool,
    pub attention: bool,
    pub image: icon::Handle,
    pub source: &'static str,
}
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub order: Vec<Key>,
    pub pinned: Vec<Key>,
    pub hidden: Vec<Key>,
    pub left: bool,
}
pub fn config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".config"))
        .join("cosmic/local.cosmic.StatusHub/v1")
}
impl Settings {
    pub fn load() -> Self {
        let read = |name: &str| fs::read_to_string(config().join(name)).ok();
        let keys = |name: &str| {
            read(name)
                .and_then(|s| ron::from_str(&s).ok())
                .unwrap_or_default()
        };
        Self {
            order: keys("order"),
            pinned: keys("pinned"),
            hidden: keys("hidden"),
            left: read("hub-side").is_some_and(|s| s.trim() == "Left"),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let dir = config();
        fs::create_dir_all(&dir)?;
        for (name, values) in [
            ("order", &self.order),
            ("pinned", &self.pinned),
            ("hidden", &self.hidden),
        ] {
            let path = dir.join(name);
            let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
            let mut file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&tmp)?;
            use std::io::Write;
            writeln!(
                file,
                "{}",
                ron::to_string(values).map_err(io::Error::other)?
            )?;
            fs::rename(tmp, path)?;
        }
        Ok(())
    }
    pub fn sort(&mut self, items: &mut [Item]) {
        for item in items.iter() {
            if !self.order.contains(&item.key) {
                self.order.push(item.key.clone());
            }
        }
        items.sort_by_key(|i| self.order.iter().position(|k| k == &i.key));
    }
    pub fn visible(&self, i: &Item) -> bool {
        !self.hidden.contains(&i.key) && (!i.passive || self.pinned.contains(&i.key))
    }
    pub fn adjust(&mut self, key: &Key, change: Change, active: &[Item]) {
        match change {
            Change::Swap(delta) => {
                let keys: Vec<_> = active.iter().map(|i| &i.key).collect();
                let Some(at) = keys.iter().position(|k| *k == key) else {
                    return;
                };
                if let Some(other) = at.checked_add_signed(delta).and_then(|n| keys.get(n)) {
                    let pos = |k| self.order.iter().position(|v| v == k);
                    if let (Some(a), Some(b)) = (pos(key), pos(other)) {
                        self.order.swap(a, b)
                    }
                }
            }
            Change::Hide | Change::Pin => {
                let (list, other) = if matches!(change, Change::Pin) {
                    (&mut self.pinned, &mut self.hidden)
                } else {
                    (&mut self.hidden, &mut self.pinned)
                };
                if list.contains(key) {
                    list.retain(|k| k != key)
                } else {
                    other.retain(|k| k != key);
                    list.push(key.clone())
                }
            }
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Change {
    Pin,
    Hide,
    Swap(isize),
}
pub fn input_method(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    [
        "fcitx",
        "org.fcitx",
        "wowtype",
        "rime",
        "ibus",
        "org.freedesktop.ibus",
    ]
    .iter()
    .any(|p| value.starts_with(p))
}
pub fn launcher(id: &str, title: &str, tooltip: &str, name: &str) -> Option<PathBuf> {
    if input_method(id) || input_method(name) {
        return None;
    }
    let dir = PathBuf::from(std::env::var_os("HOME")?)
        .join(".local/lib/cosmic-status-hub/launcher-icons");
    let stem = id.rsplit_once("_status_icon_").map_or("", |(s, _)| {
        if s.eq_ignore_ascii_case("chrome") {
            ""
        } else {
            s
        }
    });
    [id, title, tooltip, stem, name]
        .into_iter()
        .find_map(|value| {
            let s = value.trim().trim_end_matches(".desktop");
            if s.is_empty()
                || s.len() > 128
                || s.starts_with('.')
                || !s
                    .chars()
                    .all(|c| c.is_alphanumeric() || " _.-+".contains(c))
            {
                return None;
            }
            let p = dir.join(format!("{}.png", s.to_ascii_lowercase()));
            p.is_file().then_some(p)
        })
}
pub type Pixmaps = Vec<(i32, i32, Vec<u8>)>;
pub fn rgba(images: Pixmaps) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, mut pixels) = images
        .into_iter()
        .filter(|(w, h, data)| {
            (1..=1024).contains(w) && (1..=1024).contains(h) && data.len() == (*w * *h * 4) as usize
        })
        .min_by_key(|(w, h, _)| {
            let n = (*w).min(*h);
            if n >= 48 { n - 48 } else { 1024 - n }
        })?;
    for p in pixels.chunks_exact_mut(4) {
        p.rotate_left(1)
    }
    Some((w as u32, h as u32, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mock(id: &str) -> Item {
        Item {
            address: id.into(),
            title: id.into(),
            key: Key {
                id: id.into(),
                dup: 0,
            },
            menu: None,
            menu_only: false,
            passive: false,
            attention: false,
            image: icon::from_name("test").handle(),
            source: "theme",
        }
    }
    #[test]
    fn retained_order_and_pins() {
        let mut prefs = Settings {
            order: ron::from_str(r#"[(id:"b",dup:0),(id:"offline",dup:0),(id:"a",dup:0)]"#)
                .unwrap(),
            ..Default::default()
        };
        let mut list = vec![mock("a"), mock("b")];
        prefs.sort(&mut list);
        assert_eq!(list[0].title, "b");
        prefs.adjust(&list[0].key, Change::Swap(1), &list);
        prefs.sort(&mut list);
        assert_eq!(list[0].title, "a");
        assert_eq!(prefs.order[1].id, "offline");
        let key = &list[0].key;
        prefs.adjust(key, Change::Pin, &list);
        assert!(prefs.pinned.contains(key));
        prefs.adjust(key, Change::Hide, &list);
        assert!(!prefs.visible(&list[0]) && !prefs.pinned.contains(key));
        prefs.adjust(key, Change::Hide, &list);
        assert!(prefs.visible(&list[0]));
    }
    #[test]
    fn live_input_modes_never_match_a_launcher() {
        for id in ["Fcitx", "org.fcitx.Fcitx5", "WowType", "Rime", "ibus"] {
            assert!(input_method(id));
            assert!(launcher(id, "FlClash", "", "").is_none());
        }
        assert!(!input_method("FlClash"));
    }
    #[test]
    fn network_argb_is_converted_and_checked() {
        let (_, _, px) = rgba(vec![
            (1, 1, vec![128, 4, 5, 6]),
            (32, 32, vec![]),
            (i32::MAX, 1, vec![]),
        ])
        .unwrap();
        assert_eq!(px, [4, 5, 6, 128]);
        assert!(rgba(vec![(-1, 0, vec![])]).is_none());
    }
}
