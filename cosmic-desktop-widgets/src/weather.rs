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

pub fn selected() -> std::io::Result<Option<Saved>> {
    #[derive(Deserialize)]
    struct Cities {
        cities: Vec<Saved>,
    }
    let bytes = match fs::read(config().join("cosmic-weather/cities.json")) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(mut saved) = serde_json::from_slice::<Cities>(&bytes)?
        .cities
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    if let Ok(bytes) = fs::read(config().join("cosmic-desktop-widgets/weather.json"))
        && let Ok(cache) = serde_json::from_slice::<Saved>(&bytes)
        && cache.city == saved.city
        && cache.weather.is_some()
    {
        saved = cache;
    }
    Ok(Some(saved))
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

// Prefer the first valid local time when midnight falls in a DST gap.
pub fn midnight(day: chrono::NaiveDate) -> Option<i64> {
    let next = day.succ_opt()?;
    (0..24).find_map(|hour| {
        next.and_hms_opt(hour, 0, 0)?
            .and_local_timezone(chrono::Local)
            .earliest()
            .map(|d| d.timestamp())
    })
}

impl Forecast {
    pub fn expiry(&self, now: chrono::DateTime<chrono::Local>) -> Option<i64> {
        let today = self.today(now);
        if self.days.len() < 6 || !self.stamp.starts_with(&today.format("%m-%d").to_string()) {
            return None;
        }
        let expires = i64::try_from(self.fetched).ok()?.checked_add(5400)?;
        let boundary = match self
            .utc_offset_seconds
            .and_then(chrono::FixedOffset::east_opt)
        {
            Some(zone) => today
                .succ_opt()?
                .and_hms_opt(0, 0, 0)?
                .and_local_timezone(zone)
                .single()?
                .timestamp(),
            None => midnight(today)?,
        };
        let at = expires.min(boundary);
        (at > now.timestamp()).then_some(at)
    }
}

#[test]
fn cache_expires_at_city_midnight_or_after_ninety_minutes() {
    let now = "2026-12-31T15:45:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap()
        .with_timezone(&chrono::Local);
    let mut f: Forecast = serde_json::from_value(serde_json::json!({
        "temp":0,"desc":"","icon":"","metrics":"","stamp":"12-31","source":"",
        "fetched":now.timestamp(),"utc_offset_seconds":28800,
        "days":vec![serde_json::json!({"date":"","icon":"","desc":"","low":0,"high":0});6]
    }))
    .unwrap();
    assert_eq!(f.expiry(now), Some(now.timestamp() + 900));
    f.utc_offset_seconds = Some(0);
    assert_eq!(f.expiry(now), Some(now.timestamp() + 5400));
    f.fetched -= 5400;
    assert_eq!(f.expiry(now), None);
}
