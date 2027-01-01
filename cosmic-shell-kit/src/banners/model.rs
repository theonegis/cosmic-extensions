// SPDX-License-Identifier: GPL-3.0-only
use crate::notify::{self, Notice, Payload};
use cosmic::{
    cosmic_config::{Config, ConfigGet},
    widget::icon,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::time::{Duration, Instant};
use zbus::zvariant::OwnedValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Default)]
pub enum Corner {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Default)]
pub enum Full {
    #[default]
    None,
    UrgentOnly,
    All,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    pub muted: bool,
    pub corner: Corner,
    pub full: Full,
    limit: usize,
    per_app: usize,
    timeouts: [Option<u32>; 3],
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            muted: false,
            corner: Corner::Top,
            full: Full::None,
            limit: 3,
            per_app: 2,
            timeouts: [Some(3000), Some(5000), None],
        }
    }
}
impl Policy {
    pub fn read() -> Self {
        let mut p = Self::default();
        if let Some(c) = notify::config() {
            p.muted = c.get(notify::KEY).unwrap_or_default();
            p.full = c.get("show_over_fullscreen").unwrap_or_default();
            p.corner = c.get("anchor").unwrap_or_else(|_| panel_corner());
            p.limit = c.get::<u32>("max_notifications").unwrap_or(3).min(100) as usize;
            p.per_app = c.get::<u32>("max_per_app").unwrap_or(2) as usize;
            for (i, key) in [
                "max_timeout_low",
                "max_timeout_normal",
                "max_timeout_urgent",
            ]
            .iter()
            .enumerate()
            {
                p.timeouts[i] = c.get(key).unwrap_or(p.timeouts[i]);
            }
        }
        p
    }
    pub fn overlay(&self, n: &Banner) -> bool {
        self.full == Full::All || self.full == Full::UrgentOnly && n.urgency == 2
    }
    fn duration(&self, urgency: u8, timeout: i32) -> Option<Duration> {
        let value = u32::try_from(timeout).unwrap_or(3000);
        let ms = value.min(self.timeouts[urgency as usize].unwrap_or(value));
        (ms > 0).then(|| Duration::from_millis(ms.into()))
    }
}
pub const PANELS: [&str; 2] = [
    "com.system76.CosmicPanel.Panel",
    "com.system76.CosmicPanel.Dock",
];
fn panel_corner() -> Corner {
    use Corner::*;
    for id in PANELS {
        let Ok(c) = Config::new(id, 1) else { continue };
        let has = |apps: &Vec<String>| {
            apps.iter().any(|a| {
                matches!(
                    a.as_str(),
                    "local.Tabler.TopbarNotifications" | "com.system76.CosmicAppletNotifications"
                )
            })
        };
        let edge = c.get::<Corner>("anchor").unwrap_or_default();
        if let Ok(Some((a, b))) = c.get::<Option<(Vec<String>, Vec<String>)>>("plugins_wings") {
            if has(&a) || has(&b) {
                return match (edge, has(&a)) {
                    (Bottom, true) | (Left, false) => BottomLeft,
                    (Bottom, false) | (Right, false) => BottomRight,
                    (Right, true) | (Top, false) => TopRight,
                    _ => TopLeft,
                };
            }
        }
        if let Ok(Some(apps)) = c.get::<Option<Vec<String>>>("plugins_center")
            && has(&apps)
        {
            return edge;
        }
    }
    Top
}

type Hints = HashMap<String, OwnedValue>;
fn text<'a>(h: &'a Hints, k: &str) -> Option<&'a str> {
    h.get(k)?.try_into().ok()
}
fn flag(h: &Hints, k: &str) -> bool {
    h.get(k)
        .is_some_and(|v| bool::try_from(v).unwrap_or_else(|_| i32::try_from(v).unwrap_or(0) != 0))
}
fn file(s: &str) -> Option<PathBuf> {
    let path = if s.starts_with("file:") {
        url::Url::parse(s).ok()?.to_file_path().ok()?
    } else {
        PathBuf::from(s)
    };
    (path.is_absolute()
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 8 * 1024 * 1024))
    .then_some(path)
}
fn raster(h: &mut Hints) -> Option<icon::Handle> {
    let raw = ["image-data", "image_data", "icon_data"]
        .into_iter()
        .find_map(|key| h.remove(key))?;
    let (w, height, stride, alpha, bits, channels, data): (i32, i32, i32, bool, i32, i32, Vec<u8>) =
        raw.try_into().ok()?;
    if !(1..=512).contains(&w)
        || !(1..=512).contains(&height)
        || bits != 8
        || channels != if alpha { 4 } else { 3 }
        || stride < w * channels
        || stride > 65536
    {
        return None;
    }
    let row = (w * channels) as usize;
    let mut pixels = Vec::with_capacity((w * height * 4) as usize);
    for y in 0..height {
        let start = (y * stride) as usize;
        for px in data
            .get(start..start + row)?
            .chunks_exact(channels as usize)
        {
            pixels.extend_from_slice(px);
            if !alpha {
                pixels.push(255);
            }
        }
    }
    Some(icon::from_raster_pixels(w as _, height as _, pixels))
}
pub fn icon_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 180 && s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
}
pub fn named(s: &str) -> icon::Handle {
    icon::from_name(if icon_name(s) {
        s.to_owned()
    } else {
        "preferences-system-notifications-symbolic".into()
    })
    .size(32)
    .handle()
}
fn sound(h: &Hints) -> Option<PathBuf> {
    if flag(h, "suppress-sound") {
        return None;
    }
    if let Some(path) = text(h, "sound-file").and_then(file) {
        return Some(path);
    }
    let name = text(h, "sound-name").filter(|s| icon_name(s))?;
    ["oga", "ogg", "wav"].into_iter().find_map(|ext| {
        file(&format!(
            "/usr/share/sounds/freedesktop/stereo/{name}.{ext}"
        ))
    })
}
#[derive(Debug)]
pub struct Banner {
    pub n: Notice,
    pub markup: String,
    pub icon: icon::Handle,
    pub progress: Option<i32>,
    pub urgency: u8,
    pub action_icons: bool,
    pub transient: bool,
    pub resident: bool,
    pub sound: Option<PathBuf>,
    pub serial: u64,
}
impl Banner {
    pub fn new(mut data: Payload, serial: u64) -> Self {
        let h = &mut data.6;
        let urgency = h
            .get("urgency")
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(1)
            .min(2);
        let transient = flag(h, "transient");
        let resident = flag(h, "resident");
        let action_icons = flag(h, "action-icons");
        let progress = h
            .get("value")
            .and_then(|v| i32::try_from(v).ok())
            .map(|v| v.clamp(0, 100));
        let sound = sound(h);
        let image = text(h, "image-path")
            .or_else(|| text(h, "image_path"))
            .unwrap_or(&data.2);
        let name = if image.is_empty() {
            text(h, "desktop-entry").unwrap_or(&data.0)
        } else {
            image
        };
        let fallback = file(name)
            .map(icon::from_path)
            .unwrap_or_else(|| named(name));
        let icon = raster(h).unwrap_or(fallback);
        if data.0.is_empty() {
            data.0 = text(h, "desktop-entry").unwrap_or("通知").to_owned();
        }
        data.4 = notify::bounded(data.4);
        let markup = data.4.clone();
        Self {
            n: Notice::from(data),
            markup,
            icon,
            progress,
            urgency,
            action_icons,
            transient,
            resident,
            sound,
            serial,
        }
    }
    pub fn action(&self, key: &str) -> Option<String> {
        self.n
            .actions
            .iter()
            .find(|a| a.0 == key)
            .or_else(|| (key == "default").then(|| self.n.actions.first()).flatten())
            .map(|a| a.0.clone())
    }
}
pub struct Entry {
    pub card: Arc<Banner>,
    pub shown: bool,
    pub deadline: Option<Instant>,
}
#[derive(Default)]
pub struct Store {
    pub policy: Policy,
    pub entries: Vec<Entry>,
    pub(super) serial: u64,
}
impl Store {
    pub fn insert(&mut self, mut payload: Payload) -> (Arc<Banner>, Option<u32>) {
        self.serial += 1;
        if payload.1 == 0 {
            payload.1 = self.serial as u32;
            while payload.1 == 0 || self.get(payload.1).is_some() {
                payload.1 = payload.1.wrapping_add(1);
            }
        }
        self.remove(payload.1);
        let timeout = payload.7;
        let card = Arc::new(Banner::new(payload, self.serial));
        let deadline = self
            .policy
            .duration(card.urgency, timeout)
            .map(|d| Instant::now() + d);
        self.entries.insert(
            0,
            Entry {
                card: card.clone(),
                shown: !self.policy.muted,
                deadline,
            },
        );
        let evicted = (self.entries.len() > 100).then(|| self.entries.pop().unwrap().card.n.id);
        (card, evicted)
    }
    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|e| e.card.n.id == id)
    }
    pub fn remove(&mut self, id: u32) -> Option<Entry> {
        let index = self.entries.iter().position(|e| e.card.n.id == id)?;
        Some(self.entries.remove(index))
    }
    pub fn visible(&self) -> Vec<Arc<Banner>> {
        let mut cards: Vec<_> = self
            .entries
            .iter()
            .filter(|e| e.shown)
            .map(|e| e.card.clone())
            .collect();
        cards.sort_by_key(|n| std::cmp::Reverse(n.urgency));
        if self.policy.per_app > 0 {
            let mut counts = HashMap::new();
            let mut extra = vec![];
            cards.retain(|n| {
                let count = counts.entry(n.n.app.clone()).or_insert(0usize);
                *count += 1;
                if n.urgency < 2 && *count > self.policy.per_app {
                    extra.push(n.clone());
                    false
                } else {
                    true
                }
            });
            cards.extend(extra);
        }
        cards.truncate(self.policy.limit);
        cards
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample(app: &str, id: u32, level: u8) -> Payload {
        (
            app.into(),
            id,
            "".into(),
            "标题".into(),
            "正文".into(),
            vec![],
            HashMap::from([("urgency".into(), level.into())]),
            -1,
        )
    }
    #[test]
    fn replace_and_prioritize() {
        let mut store = Store::default();
        for _ in 0..4 {
            store.insert(sample("app", 0, 1));
        }
        store.insert(sample("urgent", 0, 2));
        store.insert(sample("other", 0, 0));
        store.insert(sample("app", 2, 1));
        assert_eq!(store.entries.len(), 6);
        assert_eq!(
            store.visible().iter().map(|n| n.n.id).collect::<Vec<_>>(),
            [5, 2, 4]
        );
        assert!(store.get(2).unwrap().card.serial > 6);
    }
    #[test]
    fn timeout_and_fullscreen() {
        let mut p = Policy::default();
        assert_eq!(p.duration(0, 9999), Some(Duration::from_secs(3)));
        assert_eq!(p.duration(2, 0), None);
        assert_eq!(p.duration(1, -1), Some(Duration::from_secs(3)));
        p.full = Full::UrgentOnly;
        assert!(p.overlay(&Banner::new(sample("app", 0, 2), 1)));
        assert!(!p.overlay(&Banner::new(sample("app", 0, 1), 1)));
    }
}
