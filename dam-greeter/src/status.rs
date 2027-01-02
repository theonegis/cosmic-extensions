// SPDX-License-Identifier: GPL-3.0-only
//! Only read the summary properties. Never enumerate networks or request secrets.
use cosmic::iced::futures::StreamExt;
use zbus::{Connection, Proxy};
const UP: &str = "org.freedesktop.UPower";
const NM: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Indicators {
    pub online: bool,
    pub wired: bool,
    pub percent: Option<u8>,
    pub charging: bool,
}
const DISPLAY: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

async fn read(bus: &Connection) -> Indicators {
    let mut values = Indicators::default();
    if let Ok(nm) = Proxy::new(bus, NM, ROOT, NM).await {
        values.online = nm.get_property::<u32>("State").await.unwrap_or(0) >= 50;
        values.wired = matches!(
            nm.get_property::<String>("PrimaryConnectionType")
                .await
                .as_deref(),
            Ok("802-3-ethernet")
        );
    }
    if let Ok(device) = Proxy::new(bus, UP, DISPLAY, "org.freedesktop.UPower.Device").await
        && device
            .get_property::<bool>("IsPresent")
            .await
            .unwrap_or(false)
    {
        values.percent = device
            .get_property::<f64>("Percentage")
            .await
            .ok()
            .map(|p| p.clamp(0., 100.).round() as u8);
        values.charging = device.get_property::<u32>("State").await.unwrap_or(0) == 1;
    }
    values
}
pub fn watch() -> impl cosmic::iced::futures::Stream<Item = Indicators> {
    use cosmic::iced::futures::{SinkExt, stream::SelectAll};
    cosmic::iced::stream::channel(
        1,
        |mut out: cosmic::iced::futures::channel::mpsc::Sender<Indicators>| async move {
            let Ok(bus) = Connection::system().await else {
                return;
            };
            let mut events = SelectAll::new();
            for path in [ROOT, DISPLAY] {
                let rule = zbus::MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .interface("org.freedesktop.DBus.Properties")
                    .unwrap()
                    .member("PropertiesChanged")
                    .unwrap()
                    .path(path)
                    .unwrap()
                    .build();
                if let Ok(signals) = zbus::MessageStream::for_match_rule(rule, &bus, Some(8)).await
                {
                    events.push(signals)
                }
            }
            let mut last = None;
            loop {
                let now = read(&bus).await;
                if last != Some(now) {
                    last = Some(now);
                    if out.send(now).await.is_err() {
                        break;
                    }
                }
                if events.next().await.is_none() {
                    break;
                }
            }
        },
    )
}

#[test]
#[ignore = "read-only check on a laptop with NetworkManager and UPower"]
fn live_read() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let bus = Connection::system().await.unwrap();
            let snapshot = read(&bus).await;
            assert!(snapshot.percent.is_some());
            let mut events = Box::pin(watch());
            let first = tokio::time::timeout(std::time::Duration::from_secs(3), events.next())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(first, snapshot);
        });
}
