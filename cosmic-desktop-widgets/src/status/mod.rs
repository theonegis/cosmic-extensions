pub mod audio;
mod draw;

use crate::refresh;
use audio::Audio;
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Battery {
    percent: Option<u8>,
    charging: bool,
    plugged: bool,
}
fn field(dir: &Path, key: &str) -> Option<String> {
    fs::read_to_string(dir.join(key))
        .ok()
        .map(|v| v.trim().to_string())
}
fn power(root: &Path) -> Battery {
    let mut battery = Battery::default();
    let mut devices = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path())
        .collect::<Vec<_>>();
    devices.sort();
    for d in devices {
        if field(&d, "scope").as_deref() == Some("Device") {
            continue;
        }
        if field(&d, "type").as_deref() == Some("Battery") {
            if battery.percent.is_some() || field(&d, "present").as_deref() == Some("0") {
                continue;
            }
            battery.percent = field(&d, "capacity")
                .and_then(|v| v.parse::<u8>().ok())
                .filter(|v| *v <= 100);
            battery.charging = field(&d, "status").as_deref() == Some("Charging");
        } else if field(&d, "online").as_deref() == Some("1") {
            battery.plugged = true;
        }
    }
    battery
}

type Counters = BTreeMap<u32, [u64; 2]>;
fn network(root: &Path) -> Counters {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| {
            let p = d.path();
            // Skip loopback, VPN, container and bridge counters. They can count
            // the same packets as the underlying Wi-Fi or Ethernet device.
            if !p.join("device").exists() || field(&p, "carrier")?.as_str() != "1" {
                return None;
            }
            Some((
                field(&p, "ifindex")?.parse().ok()?,
                [
                    field(&p, "statistics/rx_bytes")?.parse().ok()?,
                    field(&p, "statistics/tx_bytes")?.parse().ok()?,
                ],
            ))
        })
        .collect()
}
fn rates(old: &Counters, new: &Counters, seconds: f64) -> Option<[f32; 2]> {
    if !(0.05..=5.).contains(&seconds) {
        return None;
    }
    let mut bytes = [0.; 2];
    let mut matched = false;
    for (id, now) in new {
        if let Some(prev) = old.get(id) {
            for i in 0..2 {
                bytes[i] += now[i].saturating_sub(prev[i]) as f64;
            }
            matched = true;
        }
    }
    matched.then(|| bytes.map(|n| (n / seconds) as f32))
}

const HISTORY: usize = 24;
#[derive(Default, Clone, Copy, Debug)]
pub struct Readings {
    pub audio: Audio,
    pub stats: Stats,
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    battery: Battery,
    network: Network,
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
struct Network {
    speed: Option<[f32; 2]>,
    history: [[f32; HISTORY]; 2],
}
#[derive(Default)]
struct Status {
    values: Stats,
    previous: Option<(Instant, Counters)>,
    battery_at: Option<Instant>,
}
pub fn watch() -> impl cosmic::iced::futures::Stream<Item = Stats> {
    let mut status = Status::default();
    refresh::samples(Duration::from_secs(1), move || {
        status.sample();
        status.values
    })
}
impl Status {
    fn sample(&mut self) {
        let now = Instant::now();
        if self.battery_at.is_none_or(|t| t.elapsed().as_secs() >= 10) {
            self.values.battery = power(Path::new("/sys/class/power_supply"));
            self.battery_at = Some(now);
        }
        let net = network(Path::new("/sys/class/net"));
        let network = &mut self.values.network;
        network.speed = self
            .previous
            .as_ref()
            .and_then(|(t, prev)| rates(prev, &net, now.duration_since(*t).as_secs_f64()));
        for (i, h) in network.history.iter_mut().enumerate() {
            if let Some(rate) = network.speed {
                h.rotate_left(1);
                h[HISTORY - 1] = rate[i];
            } else {
                h.fill(0.);
            }
        }
        self.previous = Some((now, net));
    }
}
impl Stats {
    pub fn speeds(&self) -> [String; 2] {
        self.network
            .speed
            .map(|rates| rates.map(draw::speed_text))
            .unwrap_or_else(|| ["—".into(), "—".into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delta_resets_and_interface_switches() {
        let a = Counters::from([(2, [100, 200]), (3, [300, 80])]);
        let b = Counters::from([(2, [110, 200]), (3, [310, 50]), (4, [7000, 9000])]);
        assert_eq!(rates(&a, &b, 2.), Some([10., 0.]));
        assert_eq!(rates(&a, &b, 50.), None);
        assert_eq!(rates(&a, &Counters::from([(4, [7000, 9000])]), 1.), None);
    }
    #[test]
    fn sysfs() {
        let root = std::env::temp_dir().join(format!("widget-fixture-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (dev, kind, value) in [
            ("BAT0", "Battery", "79"),
            ("AC", "Mains", "0"),
            ("headset", "Battery", "100"),
        ] {
            let d = root.join(dev);
            fs::create_dir(&d).unwrap();
            fs::write(d.join("type"), kind).unwrap();
            fs::write(d.join("capacity"), value).unwrap();
        }
        fs::write(root.join("AC/online"), "1").unwrap();
        fs::write(root.join("headset/scope"), "Device").unwrap();
        let b = power(&root);
        assert_eq!(b.percent, Some(79));
        assert!(b.plugged && !b.charging);
        fs::write(root.join("BAT0/present"), "0").unwrap();
        assert_eq!(power(&root).percent, None);
        for dev in ["wlan", "tun"] {
            let d = root.join(dev);
            fs::create_dir_all(d.join("statistics")).unwrap();
            for (key, val) in [
                ("ifindex", if dev == "tun" { "8" } else { "4" }),
                ("carrier", "1"),
                ("statistics/rx_bytes", "10"),
                ("statistics/tx_bytes", "7"),
            ] {
                fs::write(d.join(key), val).unwrap();
            }
        }
        fs::create_dir(root.join("wlan/device")).unwrap();
        assert_eq!(network(&root), Counters::from([(4, [10, 7])]));
        fs::remove_dir_all(root).unwrap();
    }
}
