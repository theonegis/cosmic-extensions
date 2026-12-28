// SPDX-License-Identifier: GPL-3.0-only
//! Read once per overlay, never in a preview frame or a rendering callback.
use std::{env, fs, path::PathBuf};

const DEFAULT: f32 = 0.88;

pub fn opacity() -> Option<f32> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    let Some(dir) = config else {
        return Some(DEFAULT);
    };
    let file = dir.join("blur-app-shell/rules.json");
    if !fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024) {
        return Some(DEFAULT);
    }
    parse(&fs::read(file).unwrap_or_default())
}

fn parse(bytes: &[u8]) -> Option<f32> {
    let rules: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
    let rule = &rules["layer:cosmic-switcher"];
    match (rule["enabled"].as_bool(), rule["opacity"].as_u64()) {
        (Some(false), _) => None,
        (Some(true), Some(n @ 20..=100)) => Some(n as f32 / 100.),
        _ => Some(DEFAULT),
    }
}

#[test]
fn independent_switcher_rule() {
    assert_eq!(parse(b"bad"), Some(DEFAULT));
    assert_eq!(
        parse(br#"{"layer:cosmic-search-light":{"enabled":false}}"#),
        Some(DEFAULT)
    );
    assert_eq!(
        parse(br#"{"layer:cosmic-switcher":{"enabled":false}}"#),
        None
    );
    assert_eq!(
        parse(br#"{"layer:cosmic-switcher":{"enabled":true,"opacity":62}}"#),
        Some(0.62)
    );
    assert_eq!(
        parse(br#"{"layer:cosmic-switcher":{"enabled":true,"opacity":5}}"#),
        Some(DEFAULT)
    );
}
