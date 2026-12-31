// One decision on the first normal window, one write on the last close.
// Foreign toplevel management has no resize/move request. Never overwrite
// geometry from older installations or retain document titles.
use super::{State, ToplevelInfo};
use std::{env, fs, path::PathBuf};

fn directory() -> Option<PathBuf> {
    let root = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))?;
    Some(root.join("cosmic-window-state"))
}

fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 220
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        && !id.split(['.', '-', '_']).any(|s| {
            let lower = s.to_ascii_lowercase();
            ["dialog", "chooser", "popup", "splash", "tooltip"]
                .iter()
                .any(|x| lower.ends_with(x))
        })
}

pub fn normal(info: &ToplevelInfo) -> bool {
    valid(&info.app_id)
        && !info.state.contains(&State::Fullscreen)
        && !info.state.contains(&State::Minimized)
        && (info.state.contains(&State::Maximized)
            || info
                .geometry
                .values()
                .any(|g| g.width >= 440 && g.height >= 300))
}

fn remembered(path: &std::path::Path, id: &str) -> bool {
    let read = |ext| fs::read_to_string(path.join(format!("{id}.{ext}"))).ok();
    if let Some(s) = read("maximized") {
        return s == "1";
    }
    read("state").is_some_and(|s| s.split_whitespace().nth(4) == Some("1"))
}

pub fn restore(id: &str) -> bool {
    directory().is_some_and(|p| remembered(&p, id))
}

pub fn save(info: &ToplevelInfo) {
    if !normal(info) {
        return;
    }
    let Some(dir) = directory() else { return };
    let id = &info.app_id;
    let max = info.state.contains(&State::Maximized);
    if remembered(&dir, id) == max {
        return;
    }
    let tmp = dir.join(format!("{id}.tmp-{}", std::process::id()));
    let result = fs::create_dir_all(&dir)
        .and_then(|_| fs::write(&tmp, if max { "1" } else { "0" }))
        .and_then(|_| fs::rename(&tmp, dir.join(format!("{id}.maximized"))));
    if let Err(err) = result {
        log::warn!("Window state: {err}");
    }
}

#[test]
fn roles_and_legacy() {
    assert!(valid("org.example.Office"));
    for id in ["", "../home", "org.FilesDialog.Rename", "Splash", "x-Popup"] {
        assert!(!valid(id));
    }
    let p = std::env::temp_dir().join(format!("switch-memory-{}", std::process::id()));
    fs::create_dir(&p).unwrap();
    fs::write(p.join("demo.state"), "20 40 800 600 1").unwrap();
    assert!(remembered(&p, "demo"));
    fs::write(p.join("demo.maximized"), "0").unwrap();
    assert!(!remembered(&p, "demo"));
    fs::remove_dir_all(p).unwrap();
}
