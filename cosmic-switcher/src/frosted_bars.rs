// SPDX-License-Identifier: GPL-3.0-only
//! Keep native blur and replay only the stock maximized geometry.
use super::{App, State};
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Native,
    Floating,
    Edge,
}

#[derive(Default)]
pub(super) struct Controller {
    last: Option<Mode>,
    tx: Option<Sender<Mode>>,
}

impl App {
    pub(super) fn sync_bars(&mut self) {
        if self.bars.tx.is_none() && self.bars.last.is_none() {
            if env::var_os("DAM_FROSTED_BARS").as_deref() != Some("1".as_ref()) {
                self.bars.last = Some(Mode::Native);
                return;
            }
            let (tx, rx) = mpsc::channel();
            self.bars.tx = Some(tx);
            thread::spawn(move || {
                while let Ok(mut mode) = rx.recv() {
                    // Coalesce the workspace and window events of a single transition.
                    while let Ok(next) = rx.recv_timeout(Duration::from_millis(45)) {
                        mode = next;
                    }
                    if let Err(err) = apply(mode) {
                        log::warn!("Panel layout: {err}");
                    }
                }
            });
        }
        let Some(tx) = &self.bars.tx else { return };
        let mut active = self.spaces.iter().filter(|s| s.active);
        let Some(space) = active.next() else { return };
        let mode = if active.next().is_some() || self.outputs.len() != 1 {
            // The All panel has one shared configuration across displays.
            Mode::Native
        } else if self.windows.iter().any(|w| {
            let info = &w.info;
            info.state.contains(&State::Maximized)
                && !info.state.contains(&State::Minimized)
                && !info.output.is_empty()
                && (info.workspace.is_empty() || info.workspace.contains(&space.handle))
        }) {
            Mode::Edge
        } else {
            Mode::Floating
        };
        if self.bars.last != Some(mode) {
            self.bars.last = Some(mode);
            let _ = tx.send(mode);
        }
    }
}

pub(super) fn restore() -> io::Result<()> {
    apply(Mode::Native)
}

fn apply(mode: Mode) -> io::Result<()> {
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or_else(|| io::Error::other("missing config directory"))?;
    // Avoid changing the relative priority of Panel and Dock: that can cause
    // cosmic-panel to destroy and recreate both layers and all their applets.
    let names = if mode == Mode::Edge {
        ["Panel", "Dock"]
    } else {
        ["Dock", "Panel"]
    };
    let first = update(&root, names[0], mode);
    if matches!(first, Ok(true)) {
        thread::sleep(Duration::from_millis(120));
    }
    update(&root, names[1], mode)?;
    first?;
    log::debug!("Panel layout {mode:?}");
    Ok(())
}

fn put(path: &Path, data: &[u8]) -> io::Result<()> {
    let temp = path.with_extension(format!("dam-{}", std::process::id()));
    use std::io::Write;
    let mut file = fs::File::create_new(&temp)?;
    let result = file.write_all(data).and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

const FIELDS: [(&str, &str); 5] = [
    ("keep_style_on_maximize", "true"),
    ("margin", "0"),
    ("anchor_gap", "false"),
    ("border_radius", "0"),
    ("expand_to_edges", "true"),
];

fn update(root: &Path, name: &str, mut mode: Mode) -> io::Result<bool> {
    let dir = root.join(format!("cosmic/com.system76.CosmicPanel.{name}/v1"));
    let journal = root.join(format!("cosmic-switcher/{name}.json"));
    let read = |key: &str| fs::read_to_string(dir.join(key));
    if mode != Mode::Native
        && (!dir.join("keep_style_on_maximize").is_file()
            || read("autohide")?.trim() != "Never"
            || read("anchor")?.trim() != if name == "Panel" { "Top" } else { "Bottom" })
    {
        mode = Mode::Native;
    }
    // Record only the keys temporarily owned, before any config write. A
    // user's edit always wins over a saved value, including after a crash.
    let mut saved: BTreeMap<String, String> = match fs::read(&journal) {
        Ok(data) => serde_json::from_slice(&data)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e),
    };
    let mut writes = Vec::new();
    let mut release = Vec::new();
    for (key, target) in FIELDS {
        let manage =
            mode == Mode::Edge || (mode == Mode::Floating && key == "keep_style_on_maximize");
        if !manage && !saved.contains_key(key) {
            continue;
        }
        let path = dir.join(key);
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            continue;
        }
        let current = read(key)?;
        if let Some(original) = saved.get(key) {
            if current.trim() != target && current != *original {
                release.push(key);
            } else if !manage {
                if current.trim() == target {
                    writes.push((path, original.clone()));
                }
                release.push(key);
            } else if current.trim() != target {
                writes.push((path, target.to_string()));
            }
        } else if manage && current.trim() != target {
            saved.insert(key.to_string(), current);
            writes.push((path, target.to_string()));
        }
    }
    if !writes.is_empty() {
        fs::create_dir_all(journal.parent().unwrap())?;
        put(&journal, &serde_json::to_vec(&saved)?)?;
        for (path, value) in &writes {
            put(path, value.as_bytes())?;
        }
    }
    if !release.is_empty() {
        for key in release {
            saved.remove(key);
        }
        if saved.is_empty() {
            fs::remove_file(journal)?;
        } else {
            put(&journal, &serde_json::to_vec(&saved)?)?;
        }
    }
    Ok(!writes.is_empty())
}

#[test]
fn layout_is_reversible_without_touching_theme_or_applets() {
    let root = env::temp_dir().join(format!("switcher-bars-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = root.join("cosmic/com.system76.CosmicPanel.Dock/v1");
    fs::create_dir_all(&dir).unwrap();
    let original = [
        ("anchor", "Bottom"),
        ("autohide", "Never"),
        ("keep_style_on_maximize", "false"),
        ("margin", "6"),
        ("border_radius", "160\n"),
        ("anchor_gap", "true"),
        ("expand_to_edges", "false"),
        ("opacity", "0.9"),
        ("plugins_center", "Some([\"demo\"])"),
    ];
    for (k, v) in original {
        fs::write(dir.join(k), v).unwrap();
    }
    let read = |k: &str| fs::read_to_string(dir.join(k)).unwrap();
    let set = |mode| update(&root, "Dock", mode).unwrap();
    assert!(set(Mode::Floating));
    assert_eq!(read("keep_style_on_maximize"), "true");
    assert_eq!(read("margin"), "6");
    assert!(set(Mode::Edge));
    for (k, v) in FIELDS {
        assert_eq!(read(k), v);
    }
    assert_eq!(read("opacity"), "0.9");
    assert_eq!(read("plugins_center"), original[8].1);
    assert!(!set(Mode::Edge));
    assert!(set(Mode::Floating));
    assert_eq!(read("border_radius"), "160\n");
    assert!(set(Mode::Edge));
    assert!(set(Mode::Native));
    for (k, v) in original {
        assert_eq!(read(k), v);
    }
    assert!(!root.join("cosmic-switcher/Dock.json").exists());
    assert!(set(Mode::Edge));
    fs::write(dir.join("margin"), "9").unwrap();
    fs::write(dir.join("autohide"), "Always").unwrap();
    assert!(set(Mode::Floating));
    assert_eq!(read("margin"), "9");
    assert_eq!(read("keep_style_on_maximize"), "false");
    assert!(!set(Mode::Edge));
    fs::remove_dir_all(root).unwrap();
}
