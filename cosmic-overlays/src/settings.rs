use crate::providers::App;
use gtk::{glib, prelude::*};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn save(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let r = f.write_all(data).and_then(|_| fs::rename(&tmp, path));
    if r.is_err() {
        let _ = fs::remove_file(tmp);
    }
    r
}
pub struct History {
    setting: PathBuf,
    file: PathBuf,
}
type Records = BTreeMap<String, (f64, f64)>;
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
fn weight(score: f64, ts: f64, time: f64) -> f64 {
    score.log2() - (time - ts).max(0.) / 604800.
}
impl History {
    pub fn new() -> Self {
        Self {
            setting: glib::user_config_dir().join("cosmic-search-light/frequent-count"),
            file: std::env::var_os("XDG_STATE_HOME")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| glib::home_dir().join(".local/state"))
                .join("cosmic-search-light/frequent.json"),
        }
    }
    pub fn count(&self) -> usize {
        fs::read_to_string(&self.setting)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .filter(|&n| n <= 50)
            .unwrap_or(7)
    }
    pub fn set(&self, n: usize) -> bool {
        save(&self.setting, format!("{}\n", n.min(50)).as_bytes()).is_ok()
    }
    fn read(&self) -> Records {
        let json = fs::read(&self.file)
            .ok()
            .and_then(|d| serde_json::from_slice::<BTreeMap<String, Value>>(&d).ok())
            .unwrap_or_default();
        json.into_iter()
            .filter_map(|(k, v)| {
                let (x, y): (f64, f64) = serde_json::from_value(v).ok()?;
                (x > 0. && y > 0. && x < 1e15 && y < 1e15).then_some((k, (x, y)))
            })
            .collect()
    }
    pub fn record(&self, id: &str) {
        if self.count() == 0 {
            return;
        }
        let t = now();
        let mut data = self.read();
        let value = data
            .get(id)
            .map(|&(s, last)| weight(s, last, t).exp2())
            .unwrap_or_default();
        data.insert(id.to_string(), (value + 1., t));
        if let Ok(bytes) = serde_json::to_vec(&data) {
            let _ = save(&self.file, &bytes);
        }
    }
    pub fn top(&self, apps: &[App]) -> Vec<usize> {
        let t = now();
        let data = self.read();
        let mut matches: Vec<_> = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.settings)
            .filter_map(|(i, a)| {
                data.get(&a.id)
                    .map(|&(s, last)| (weight(s, last, t), last, i))
            })
            .collect();
        matches.sort_by(|a, b| b.partial_cmp(a).unwrap());
        matches
            .into_iter()
            .take(self.count())
            .map(|v| v.2)
            .collect()
    }
}

fn setting(group: &str, key: &str) -> String {
    for prefix in [
        glib::user_config_dir().join("cosmic"),
        PathBuf::from("/usr/share/cosmic"),
    ] {
        if let Ok(s) = fs::read_to_string(
            prefix
                .join(format!("com.system76.CosmicTheme.{group}"))
                .join(key),
        ) {
            return s.trim().to_owned();
        }
    }
    String::new()
}
fn color(s: &str, key: &str, default: &str) -> String {
    s.lines()
        .find_map(|l| {
            l.strip_prefix(&format!("    {key}: \""))
                .and_then(|s| s.split('"').next())
                .filter(|s| {
                    s.starts_with('#')
                        && s.len() == 7
                        && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
                })
        })
        .unwrap_or(default)
        .into()
}
fn opacity(path: &Path, grid: bool) -> Option<f64> {
    let default = Some(0.64);
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
    {
        return default;
    }
    let v = fs::read(path)
        .ok()
        .and_then(|s| serde_json::from_slice::<Value>(&s).ok())
        .unwrap_or_default();
    let rule = &v[if grid {
        "layer:cosmic-app-grid"
    } else {
        "layer:cosmic-search-light"
    }];
    match rule["enabled"].as_bool() {
        Some(false) => None,
        Some(true) => rule["opacity"]
            .as_u64()
            .filter(|n| (20..=100).contains(n))
            .map(|n| n as f64 / 100.)
            .or(default),
        _ => default,
    }
}
unsafe extern "C" {
    fn frost_configure(panel: *mut gtk::ffi::GtkWidget, radius: i32, enabled: i32);
}
pub fn apply(
    panel: &gtk::Box,
    grid: bool,
    plain: bool,
    provider: &gtk::CssProvider,
    previous: &mut String,
) {
    let dark = setting("Mode/v1", "is_dark") == "true";
    let group = if dark { "Dark/v2" } else { "Light/v2" };
    let secondary = setting(group, "secondary");
    let accent = setting(group, "accent");
    let surface = color(&secondary, "base", if dark { "#292929" } else { "#fcfcfc" });
    let ink = color(&secondary, "on", if dark { "#ffffff" } else { "#191919" });
    let accent = color(&accent, "base", if dark { "#63d0df" } else { "#2e496d" });
    let icon = setting(group, "icon_theme");
    let icon = icon.trim_matches('"');
    if let Some(st) = gtk::Settings::default()
        && !icon.is_empty()
        && st.gtk_icon_theme_name().as_deref() != Some(icon)
    {
        st.set_gtk_icon_theme_name(Some(icon))
    }
    let font = setting(group, "font");
    let family = font
        .split_once("family: \"")
        .and_then(|(_, s)| s.split('"').next())
        .filter(|s| !s.contains('\\'))
        .unwrap_or("Sans");
    let alpha = opacity(
        &glib::user_config_dir().join("blur-app-shell/rules.json"),
        grid,
    );
    let css = include_str!("style.css")
        .replace("$surface", &surface)
        .replace("$ink", &ink)
        .replace("$accent", &accent)
        .replace("$family", family)
        .replace("$muted", if dark { "0.91" } else { "0.82" })
        .replace("$detail", if dark { "0.80" } else { "0.58" })
        .replace(
            "$grid",
            if dark {
                "mix(@surface,black,0.55)"
            } else {
                "@surface"
            },
        )
        .replace(
            "$light",
            if dark {
                "mix(@surface,black,0.70)"
            } else {
                "@surface"
            },
        )
        .replace("$alpha", &alpha.unwrap_or(1.).to_string())
        .replace("$shine", if dark { "0.024" } else { "0.074" })
        .replace("$edge", if dark { "0.19" } else { "0.55" });
    if css != *previous {
        provider.load_from_string(&css);
        *previous = css
    }
    // GTK owns this widget and tears down its Wayland listener on dispose.
    unsafe {
        frost_configure(
            panel.as_ptr().cast(),
            if grid { 22 } else { 16 },
            i32::from(alpha.is_some() && !plain),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking() {
        assert!(weight(3., 0., 604800.) < weight(2., 604800., 604800.));
    }
    #[test]
    fn persistence() {
        let dir = std::env::temp_dir().join(format!("overlay-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let h = History {
            setting: dir.join("n"),
            file: dir.join("data"),
        };
        assert_eq!(h.count(), 7);
        h.record("app");
        h.record("app");
        assert!(h.read()["app"].0 > 1.99);
        h.set(0);
        h.record("ignored");
        assert!(!h.read().contains_key("ignored"));
        assert_eq!(opacity(&h.file, false), Some(0.64));
        save(
            &h.file,
            br#"{"layer:cosmic-search-light":{"enabled":false},"layer:cosmic-app-grid":{"enabled":true,"opacity":70}}"#,
        )
        .unwrap();
        assert_eq!(opacity(&h.file, false), None);
        assert_eq!(opacity(&h.file, true), Some(0.70));
        fs::remove_dir_all(dir).unwrap();
    }
}
