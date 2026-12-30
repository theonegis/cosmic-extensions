use crate::config;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, time::Duration};

#[derive(Clone, Copy, Debug)]
pub enum RefreshState {
    Idle,
    Loading(std::time::Instant),
    Failed,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Day {
    pub date: String,
    pub icon: String,
    pub desc: String,
    pub low: i32,
    pub high: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Forecast {
    pub temp: i32,
    pub desc: String,
    pub icon: String,
    pub metrics: String,
    pub stamp: String,
    pub source: String,
    pub fetched: u64,
    pub utc_offset_seconds: Option<i32>,
    pub days: Vec<Day>,
}

#[derive(Deserialize, Serialize)]
pub struct Saved {
    pub city: Value,
    pub weather: Option<Forecast>,
}

pub fn selected() -> Option<Saved> {
    #[derive(Deserialize)]
    struct Cities {
        cities: Vec<Saved>,
    }
    let bytes = fs::read(config().join("cosmic-weather/cities.json")).ok()?;
    let mut saved = serde_json::from_slice::<Cities>(&bytes)
        .ok()?
        .cities
        .into_iter()
        .next()?;
    if let Ok(bytes) = fs::read(config().join("cosmic-desktop-widgets/weather.json"))
        && let Ok(cache) = serde_json::from_slice::<Saved>(&bytes)
        && cache.city == saved.city
        && cache.weather.is_some()
    {
        saved = cache;
    }
    Some(saved)
}

pub async fn fetch(city: Value) -> Result<Forecast, String> {
    let mut cmd = tokio::process::Command::new("/usr/bin/python3");
    cmd.args([
        "-I",
        "-c",
        include_str!("../../cosmic-weather/src/weather.py"),
        "desktop",
        &city.to_string(),
    ])
    .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(25), cmd.output())
        .await
        .map_err(|_| "更新超时")?
        .map_err(|_| "无法启动 Python 3")?;
    if !out.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
        return Err("更新失败".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "预报数据错误".into())
}

impl Forecast {
    pub fn today(&self, now: chrono::DateTime<chrono::Local>) -> chrono::NaiveDate {
        self.utc_offset_seconds
            .and_then(chrono::FixedOffset::east_opt)
            .map_or_else(
                || now.date_naive(),
                |zone| now.with_timezone(&zone).date_naive(),
            )
    }
}
