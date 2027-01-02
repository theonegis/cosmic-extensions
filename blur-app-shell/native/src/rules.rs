// SPDX-License-Identifier: GPL-3.0-only
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

pub type Rules = BTreeMap<String, u32>;
pub fn key(id: &str) -> String {
    id.trim().trim_end_matches(".desktop").to_lowercase()
}

pub fn load(path: &Path) -> Result<Rules> {
    if !path.try_exists()? {
        return Ok(Rules::new());
    }
    let root: Value = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(root.is_object(), "rules.json must be an object");
    let mut out = Rules::new();
    for (id, r) in root.as_object().unwrap() {
        if id.starts_with("layer:") || r["enabled"] != true {
            continue;
        }
        let Some(opacity @ 20..=100) = r["opacity"].as_u64() else {
            continue;
        };
        if let Some(aliases) = r["aliases"].as_array() {
            for alias in aliases.iter().filter_map(Value::as_str) {
                out.entry(key(alias)).or_insert(opacity as u32);
            }
        }
        out.insert(key(id), opacity as u32);
    }
    out.remove("");
    Ok(out)
}

#[test]
fn aliases_and_layers() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(),r#"{"App.desktop":{"enabled":true,"opacity":75,"aliases":["Alias"]},"layer:test":{"enabled":true,"opacity":99},"Off":{"enabled":false,"opacity":50}}"#).unwrap();
    assert_eq!(
        load(file.path()).unwrap(),
        Rules::from([("app".into(), 75), ("alias".into(), 75)])
    );
}

// Keep the opt-in bound to the selected launcher, not to an alias used by
// another launcher. Resolution of the surface itself is exact too.
pub fn buttons(path: &Path, launcher: &str) -> Option<crate::buttons::Calibration> {
    if launcher.is_empty() || launcher.starts_with("layer:") {
        return None;
    }
    let root: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let r = root
        .as_object()?
        .iter()
        .find(|(id, _)| key(id) == launcher)?
        .1;
    let cal: crate::buttons::Calibration =
        serde_json::from_value(r.get("buttons")?.clone()).ok()?;
    let id = key(&cal.app_id);
    if id.is_empty()
        || !cal.layout.valid()
        || !(id == launcher
            || r["aliases"]
                .as_array()
                .is_some_and(|v| v.iter().filter_map(Value::as_str).any(|s| key(s) == id)))
    {
        return None;
    }
    Some(cal)
}

#[test]
fn independent_button_rules() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(),r#"{"One":{"enabled":false,"aliases":["org.App"],"buttons":{"app_id":"org.App","layout":{"pitch":32,"right":16,"center":17}}}}"#).unwrap();
    assert!(load(file.path()).unwrap().is_empty());
    assert!(buttons(file.path(), "one").is_some());
    assert!(buttons(file.path(), "other").is_none());
    assert!(buttons(file.path(), "org.app").is_none());
}
