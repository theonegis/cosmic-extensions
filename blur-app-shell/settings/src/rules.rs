// SPDX-License-Identifier: GPL-3.0-only
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

pub type Rules = BTreeMap<String, Rule>;
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[serde(rename = "磨砂效果")]
    Frost,
    #[serde(rename = "玻璃效果")]
    Glass,
    #[serde(rename = "自定义")]
    Custom,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Frost, Self::Glass, Self::Custom];
    pub fn label(self) -> &'static str {
        match self {
            Self::Frost => "磨砂效果",
            Self::Glass => "玻璃效果",
            Self::Custom => "自定义",
        }
    }
    pub fn preset(self) -> Option<(u8, u8)> {
        match self {
            Self::Frost => Some((10, 82)),
            Self::Glass => Some((4, 68)),
            Self::Custom => None,
        }
    }
}

// Old files may omit these keys. An explicit null is not a valid value.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub enabled: bool,
    pub strength: u8,
    pub opacity: u8,
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttons: Option<crate::buttons::Calibration>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    mode: Option<Mode>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    custom_strength: Option<u8>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    custom_opacity: Option<u8>,
    // Preserve unknown fields and rules for uninstalled apps.
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Rule {
    pub fn new(panel_opacity: Option<u8>, aliases: Vec<String>) -> Self {
        let (strength, opacity) = match panel_opacity {
            Some(opacity) => (9, opacity),
            None => Mode::Frost.preset().unwrap(),
        };
        Self {
            enabled: panel_opacity.is_some(),
            strength,
            opacity,
            aliases,
            buttons: None,
            mode: None,
            custom_strength: panel_opacity.map(|_| strength),
            custom_opacity: panel_opacity,
            extra: Map::new(),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode.unwrap_or_else(|| {
            Mode::ALL
                .into_iter()
                .find(|m| m.preset() == Some((self.strength, self.opacity)))
                .unwrap_or(Mode::Custom)
        })
    }

    pub fn choose(&mut self, mode: Mode) {
        self.mode = Some(mode);
        (self.strength, self.opacity) = mode.preset().unwrap_or((
            self.custom_strength.unwrap_or(self.strength),
            self.custom_opacity.unwrap_or(self.opacity),
        ));
    }

    pub fn adjust(&mut self, strength: u8, opacity: u8) {
        self.mode = Some(Mode::Custom);
        self.strength = strength;
        self.opacity = opacity;
        self.custom_strength = Some(strength);
        self.custom_opacity = Some(opacity);
    }

    fn valid(&self) -> bool {
        [Some(self.strength), self.custom_strength]
            .into_iter()
            .flatten()
            .all(|x| (1..=14).contains(&x))
            && [Some(self.opacity), self.custom_opacity]
                .into_iter()
                .flatten()
                .all(|x| (20..=100).contains(&x))
    }
}

fn validate(rules: &Rules) -> io::Result<()> {
    if rules.values().all(Rule::valid) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "应用规则格式错误",
        ))
    }
}

pub fn read(path: &Path) -> io::Result<Rules> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
            return Err(io::Error::other("配置文件不可用"));
        }
    }
    let bytes = match fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Rules::new()),
        Err(e) => return Err(e),
    };
    let mut raw: Map<String, Value> = serde_json::from_slice(&bytes)?;
    for (id, value) in &mut raw {
        if id.starts_with("layer:") {
            if let Some(fields) = value.as_object_mut() {
                fields
                    .entry("aliases")
                    .or_insert_with(|| Value::Array(vec![]));
                fields.entry("strength").or_insert(Value::from(9));
            }
        }
    }
    let rules = serde_json::from_value(Value::Object(raw))?;
    validate(&rules)?;
    Ok(rules)
}

pub fn save(path: &Path, rules: &Rules) -> io::Result<()> {
    validate(rules)?;
    let data = serde_json::to_vec_pretty(rules)?;
    if data.len() > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "配置超过 1 MiB"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("无法确定配置目录"))?;
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(&data)?;
    tmp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    #[test]
    fn accepts_legacy_and_preserves_extensions() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("rules.json");
        let old = r#"{"App":{"enabled":true,"aliases":["Foo"],"strength":4,"opacity":68,"color":"test"}}"#;
        fs::write(&p, old).unwrap();
        let before = fs::metadata(&p).unwrap().ino();
        let mut data = read(&p).unwrap();
        assert_eq!(data["App"].mode(), Mode::Glass);
        let rule = data.get_mut("App").unwrap();
        rule.adjust(11, 72);
        rule.choose(Mode::Frost);
        rule.choose(Mode::Custom);
        save(&p, &data).unwrap();
        let rule = &read(&p).unwrap()["App"];
        assert_eq!((rule.strength, rule.opacity), (11, 72));
        assert_eq!(rule.extra["color"], "test");
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_ne!(fs::metadata(&p).unwrap().ino(), before);
    }

    #[test]
    fn rejects_invalid_without_overwriting() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("rules.json");
        for bad in [
            "[]",
            "{}",
            r#"{"enabled":true,"aliases":[],"strength":14,"opacity":101}"#,
            r#"{"enabled":true,"aliases":[],"strength":1,"opacity":80,"mode":null}"#,
            r#"{"enabled":false,"aliases":[],"strength":14,"opacity":80,"custom_strength":15}"#,
        ] {
            fs::write(&p, format!("{{\"app\":{bad}}}")).unwrap();
            assert!(read(&p).is_err());
        }
        let previous = fs::read(&p).unwrap();
        let large = Rule::new(None, vec!["a".repeat(MAX_BYTES)]);
        assert!(save(&p, &Rules::from([("app".into(), large)])).is_err());
        assert_eq!(fs::read(&p).unwrap(), previous);
    }
}
