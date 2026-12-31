use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn runtime() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").expect("缺少 XDG_RUNTIME_DIR"))
        .join("cosmic-privacy")
}
pub fn executable(pid: u32) -> Option<String> {
    let file = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some(
        file.file_name()?
            .to_string_lossy()
            .trim_end_matches(" (deleted)")
            .to_owned(),
    )
}
pub fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'/'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(80)
        .collect()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Kind {
    Mic,
    Camera,
    Screen,
    Shot,
    Control,
    Audio,
}
impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Mic => "麦克风",
            Self::Camera => "摄像头",
            Self::Screen => "屏幕共享",
            Self::Shot => "截取画面",
            Self::Control => "键鼠控制",
            Self::Audio => "系统声音",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub app: String,
    pub pid: u32,
    pub via: String,
    pub since: u64,
    pub stream: Option<(u32, u64)>,
}
impl Item {
    pub fn new(kind: Kind, app: &str, pid: u32, via: &str) -> Self {
        let app = clean(app);
        Self {
            kind,
            app: if app.is_empty() {
                "未知应用".into()
            } else {
                app
            },
            pid,
            via: via.into(),
            since: now(),
            stream: None,
        }
    }
}
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    pub active: Vec<Item>,
    pub recent: Vec<(Item, u64)>,
    pub unavailable: Vec<String>,
}
impl Snapshot {
    pub fn read() -> io::Result<Self> {
        let data = fs::read(runtime().join("status.json"))?;
        Ok(serde_json::from_slice(&data)?)
    }
    pub fn publish(&self) -> io::Result<()> {
        let tmp = runtime().join("status.new");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, runtime().join("status.json"))
    }
}
#[derive(Default)]
pub struct Tracker {
    pub sources: BTreeMap<&'static str, Vec<Item>>,
    pub pulses: BTreeMap<(Kind, String, u32), (Item, u64)>,
    pub last: Snapshot,
}
impl Tracker {
    pub fn pulse(&mut self, item: Item, at: u64) {
        self.pulses
            .insert((item.kind, item.app.clone(), item.pid), (item, at + 5));
    }
    pub fn update(&mut self, at: u64, unavailable: Vec<String>) -> bool {
        self.pulses.retain(|_, (_, until)| *until > at);
        let mut active = self.sources.values().flatten().cloned().collect::<Vec<_>>();
        for (event, _) in self.pulses.values() {
            if !active
                .iter()
                .any(|a| a.kind == event.kind && a.pid == event.pid && a.app == event.app)
            {
                active.push(event.clone());
            }
        }
        active.sort_by_key(|i| (i.kind, i.pid, i.app.clone(), i.stream));
        let same = |a: &Item, b: &Item| {
            a.kind == b.kind
                && a.app == b.app
                && a.pid == b.pid
                && a.via == b.via
                && a.stream == b.stream
        };
        active.dedup_by(|a, b| same(a, b));
        for item in &mut active {
            if let Some(old) = self.last.active.iter().find(|a| same(item, a)) {
                item.since = old.since;
            }
        }
        if self.last.active == active && unavailable == self.last.unavailable {
            return false;
        }
        for old in &self.last.active {
            if !active.iter().any(|a| same(a, old)) {
                self.last.recent.insert(0, (old.clone(), at));
            }
        }
        self.last.recent.truncate(20);
        self.last.active = active;
        self.last.unavailable = unavailable;
        true
    }
}
#[test]
fn pulses_expire_and_history_is_bounded() {
    let mut t = Tracker::default();
    for n in 0..24 {
        let now = 10 * n;
        t.pulse(Item::new(Kind::Shot, "test", 1, "Portal"), now);
        t.update(now, vec![]);
        assert_eq!(t.last.active.len(), 1);
        assert!(!t.update(now + 4, vec![]));
        t.update(now + 5, vec![]);
        assert!(t.last.active.is_empty());
    }
    assert_eq!(t.last.recent.len(), 20);
}
