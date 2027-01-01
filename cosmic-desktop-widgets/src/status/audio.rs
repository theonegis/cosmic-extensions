use cosmic::iced::{
    futures::{SinkExt, Stream},
    stream,
};
use serde_json::Value;
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    time::{sleep, timeout},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Speaker,
    Headphones,
    Bluetooth,
    InternalMic,
    ExternalMic,
    HeadsetMic,
    BluetoothMic,
}
impl Route {
    pub fn label(self) -> &'static str {
        match self {
            Self::Speaker => "扬声器",
            Self::Headphones => "耳机",
            Self::Bluetooth => "蓝牙耳机",
            Self::InternalMic => "内置麦克风",
            Self::ExternalMic => "外接麦克风",
            Self::HeadsetMic => "耳麦",
            Self::BluetoothMic => "蓝牙麦克风",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub route: Route,
    pub percent: u16,
    pub muted: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Audio {
    pub output: Option<Level>,
    pub input: Option<Level>,
}

fn level(devices: &Value, name: &str, input: bool) -> Option<Level> {
    let d = devices.as_array()?.iter().find(|d| d["name"] == name)?;
    if input && (name.ends_with(".monitor") || d["properties"]["device.class"] == "monitor") {
        return None;
    }
    // A single analog device can advertise both headphones and speakers.
    // Inspect only its selected port, never the list of available ports.
    let port = d["active_port"]
        .as_str()
        .or_else(|| d["active_port"]["name"].as_str())
        .unwrap_or("");
    let active = d["ports"]
        .as_array()
        .and_then(|ports| ports.iter().find(|p| p["name"] == port));
    let props = &d["properties"];
    let words = |fields: &[&Value]| {
        fields
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    };
    let selected = active.map_or_else(
        || port.to_ascii_lowercase(),
        |p| words(&[&p["name"], &p["type"], &p["description"]]),
    );
    let device = words(&[
        &d["name"],
        &props["device.bus"],
        &props["device.api"],
        &props["device.form_factor"],
        &props["device.icon_name"],
        &d["description"],
    ]);
    let bt = device.contains("bluez") || device.contains("bluetooth");
    let phones = |s: &str| {
        [
            "headphone",
            "headset",
            "earbud",
            "earphone",
            "airpods",
            "耳机",
            "耳麦",
        ]
        .iter()
        .any(|w| s.contains(w))
    };
    let headset = phones(&selected) || (!selected.contains("speaker") && phones(&device));
    // Some UCM profiles expose the jack simply as "[In] Mic1".
    // There the availability group is the only distinction from the array.
    let mic_jack = active.is_some_and(|p| p["availability_group"] == "Mic")
        && !selected.contains("internal")
        && !selected.contains("digital microphone");
    let route = if input {
        if bt {
            Route::BluetoothMic
        } else if headset {
            Route::HeadsetMic
        } else if mic_jack
            || device.contains("usb")
            || [
                "external",
                "line-in",
                "front-mic",
                "rear-mic",
                "analog-input-mic",
                "外接",
            ]
            .iter()
            .any(|s| selected.contains(s))
        {
            Route::ExternalMic
        } else {
            Route::InternalMic
        }
    } else if bt && !selected.contains("speaker") && (headset || !device.contains("speaker")) {
        Route::Bluetooth
    } else if headset {
        Route::Headphones
    } else {
        Route::Speaker
    };
    let channels = d["volume"].as_object()?;
    let gain = channels
        .values()
        .filter_map(|v| v["value"].as_u64())
        .max()?;
    Some(Level {
        route,
        percent: (gain as f64 * 100. / 65536.).round() as u16,
        muted: d["mute"].as_bool()?,
    })
}

fn pactl() -> Command {
    let mut cmd = Command::new("pactl");
    cmd.env("LC_ALL", "C")
        .kill_on_drop(true)
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    cmd
}
async fn query(args: &[&str]) -> Option<Value> {
    let out = timeout(
        Duration::from_secs(2),
        pactl().args(["-f", "json"]).args(args).output(),
    )
    .await
    .ok()?
    .ok()?;
    out.status
        .success()
        .then(|| serde_json::from_slice(&out.stdout).ok())
        .flatten()
}
pub async fn snapshot() -> Option<Audio> {
    let info = query(&["info"]).await?;
    let mut audio = Audio::default();
    if let Some(name) = info["default_sink_name"].as_str() {
        audio.output = level(&query(&["list", "sinks"]).await?, name, false);
    }
    if let Some(name) = info["default_source_name"].as_str() {
        audio.input = level(&query(&["list", "sources"]).await?, name, true);
    }
    Some(audio)
}
fn relevant(line: &str) -> bool {
    matches!(
        line.split_once(" on ")
            .and_then(|(_, s)| s.split_whitespace().next()),
        Some("server" | "sink" | "source" | "card")
    )
}

async fn wait_change<R: tokio::io::AsyncBufRead + Unpin>(lines: &mut tokio::io::Lines<R>) -> bool {
    while let Ok(Some(line)) = lines.next_line().await {
        if relevant(&line) {
            // Only start a timer after the first event of a route-switch burst.
            return timeout(Duration::from_millis(95), async {
                while let Ok(Some(_)) = lines.next_line().await {}
            })
            .await
            .is_err();
        }
    }
    false
}

// Dropping the subscription also stops the child process. Reconnect on EOF,
// pipe error or a failed snapshot, including a server restart during a query.
pub fn watch() -> impl Stream<Item = Audio> {
    stream::channel(1, async |mut tx| {
        let mut last = None;
        loop {
            if let Ok(mut child) = pactl().arg("subscribe").stdout(Stdio::piped()).spawn() {
                let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
                while let Some(audio) = snapshot().await {
                    if last.replace(audio) != Some(audio) && tx.send(audio).await.is_err() {
                        return;
                    }
                    if !wait_change(&mut lines).await {
                        break;
                    }
                }
            }
            let empty = Audio::default();
            if last.replace(empty) != Some(empty) && tx.send(empty).await.is_err() {
                return;
            }
            sleep(Duration::from_secs(3)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn audio_ignores_clients_batches_routes_and_detects_disconnect() {
        use tokio::io::AsyncWriteExt;
        let (mut out, input) = tokio::io::duplex(256);
        let mut lines = BufReader::new(input).lines();
        out.write_all(b"Event 'new' on client #42\n").await.unwrap();
        assert!(
            timeout(Duration::from_millis(25), wait_change(&mut lines))
                .await
                .is_err()
        );
        out.write_all(b"Event 'change' on sink #1\nEvent 'change' on source #2\n")
            .await
            .unwrap();
        assert!(
            timeout(Duration::from_secs(1), wait_change(&mut lines))
                .await
                .unwrap()
        );
        drop(out);
        assert!(!wait_change(&mut lines).await);
    }

    use serde_json::json;
    fn fixture(name: &str, port: &str, bus: &str) -> Value {
        json!([{"name":name,"active_port":port,"mute":true,
            "properties":{"device.bus":bus},"ports":[{"name":"a","type":"Headphones"},{"name":"b","type":"Speaker"}],
            "volume":{"l":{"value":32768},"r":{"value":65536}}}])
    }
    #[test]
    fn active_only() {
        let a = fixture("alsa", "b", "pci");
        assert_eq!(
            level(&a, "alsa", false),
            Some(Level {
                route: Route::Speaker,
                percent: 100,
                muted: true
            })
        );
        assert!(level(&a, "unplugged", false).is_none());
        assert_eq!(
            level(&fixture("alsa", "a", "pci"), "alsa", false)
                .unwrap()
                .route,
            Route::Headphones
        );
    }
    #[test]
    fn ucm_analog_mic_jack() {
        let mut mic = fixture("alsa", "[In] Mic1", "pci");
        mic[0]["ports"] = json!([{"name":"[In] Mic1","description":"Stereo Microphone","availability_group":"Mic"}]);
        assert_eq!(level(&mic, "alsa", true).unwrap().route, Route::ExternalMic);
    }
    #[test]
    fn inputs_and_bluetooth() {
        for (name, port, bus, input, expected) in [
            (
                "speaker",
                "headphones",
                "bluetooth",
                false,
                Route::Bluetooth,
            ),
            (
                "bluez_output.x",
                "speaker",
                "bluetooth",
                false,
                Route::Speaker,
            ),
            (
                "bluez_output.x",
                "headset",
                "bluetooth",
                false,
                Route::Bluetooth,
            ),
            (
                "bluez_input.x",
                "handsfree",
                "bluetooth",
                true,
                Route::BluetoothMic,
            ),
            ("alsa", "[In] Mic2", "pci", true, Route::InternalMic),
            (
                "alsa",
                "analog-input-headset-mic",
                "pci",
                true,
                Route::HeadsetMic,
            ),
            ("alsa", "microphone", "usb", true, Route::ExternalMic),
        ] {
            assert_eq!(
                level(&fixture(name, port, bus), name, input).unwrap().route,
                expected
            );
        }
        assert_eq!(
            level(&fixture("out.monitor", "x", "pci"), "out.monitor", true),
            None
        );
        assert!(relevant("Event 'change' on sink #47"));
        assert!(!relevant("Event 'new' on client #47"));
    }
}
