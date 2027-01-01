// One system bus connection per visible device view. Subscribe before taking
// snapshots so a change during enumeration is queued rather than lost.
use crate::{Msg, island::Action};
use cosmic::iced::{
    futures::{FutureExt, SinkExt, Stream, StreamExt, stream::SelectAll},
    stream,
};
use std::{collections::HashMap, path::Path, time::Duration};
use tokio::time::{sleep, timeout};
use zbus::{Connection, MatchRule, Message, MessageStream, message::Type, zvariant::OwnedValue};

const POWER: &str = "org.freedesktop.UPower";
const BLUEZ: &str = "org.bluez";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Default, Debug, PartialEq)]
struct Changes {
    power: bool,
    bluetooth: bool,
}
impl Changes {
    fn record(&mut self, msg: &Message) {
        let h = msg.header();
        let Some(interface) = h.interface() else {
            return;
        };
        let Some(member) = h.member() else { return };
        match (interface.as_str(), member.as_str()) {
            (PROPERTIES, "PropertiesChanged") => {
                type Fields = HashMap<String, OwnedValue>;
                if let Ok((name, changed, invalid)) =
                    msg.body().deserialize::<(String, Fields, Vec<String>)>()
                {
                    let has = |keys: &[&str]| {
                        changed
                            .keys()
                            .chain(&invalid)
                            .any(|k| keys.contains(&k.as_str()))
                    };
                    match name.as_str() {
                        POWER => self.power |= has(&["OnBattery"]),
                        "org.freedesktop.UPower.Device" => {
                            self.power |=
                                has(&["IsPresent", "Online", "Percentage", "State", "PowerSupply"])
                        }
                        "org.bluez.Adapter1" => self.bluetooth |= has(&["Powered"]),
                        "org.bluez.Device1" => self.bluetooth |= has(&["Connected", "Alias"]),
                        _ => (),
                    }
                }
            }
            (POWER, "DeviceAdded" | "DeviceRemoved") => self.power = true,
            ("org.freedesktop.DBus.ObjectManager", "InterfacesAdded" | "InterfacesRemoved") => {
                self.bluetooth = true
            }
            ("org.freedesktop.DBus", "NameOwnerChanged") => {
                if let Ok((name, _, _)) = msg.body().deserialize::<(String, String, String)>() {
                    self.power |= name == POWER;
                    self.bluetooth |= name == BLUEZ;
                }
            }
            ("org.freedesktop.login1.Manager", "PrepareForSleep")
                if matches!(msg.body().deserialize::<bool>(), Ok(false)) =>
            {
                self.power = true;
                self.bluetooth = true;
            }
            _ => (),
        }
    }
}

async fn subscribe(bus: &Connection, device: bool) -> zbus::Result<SelectAll<MessageStream>> {
    let mut streams = SelectAll::new();
    let signal = || MatchRule::builder().msg_type(Type::Signal);
    let mut rules = vec![
        signal()
            .sender(POWER)?
            .path_namespace("/org/freedesktop/UPower")?
            .build(),
        signal()
            .sender("org.freedesktop.login1")?
            .interface("org.freedesktop.login1.Manager")?
            .member("PrepareForSleep")?
            .build(),
    ];
    if device {
        rules.push(
            signal()
                .sender(BLUEZ)?
                .interface(PROPERTIES)?
                .path_namespace("/org/bluez")?
                .build(),
        );
        rules.push(
            signal()
                .sender(BLUEZ)?
                .interface("org.freedesktop.DBus.ObjectManager")?
                .build(),
        );
    }
    for name in [POWER].into_iter().chain(device.then_some(BLUEZ)) {
        rules.push(
            signal()
                .sender("org.freedesktop.DBus")?
                .interface("org.freedesktop.DBus")?
                .member("NameOwnerChanged")?
                .arg(0, name)?
                .build(),
        );
    }
    for rule in rules {
        streams.push(MessageStream::for_match_rule(rule, bus, Some(64)).await?);
    }
    Ok(streams)
}

async fn bluetooth(bus: &Connection) -> Option<String> {
    let bluez = zbus::fdo::ObjectManagerProxy::builder(bus)
        .destination("org.bluez")
        .ok()?
        .path("/")
        .ok()?
        .build()
        .await
        .ok()?;
    let mut names = vec![];
    let mut powered = false;
    for interfaces in bluez.get_managed_objects().await.ok()?.into_values() {
        for (name, fields) in interfaces {
            let enabled =
                |key: &str| fields.get(key).and_then(|v| bool::try_from(v).ok()) == Some(true);
            match name.as_str() {
                "org.bluez.Adapter1" => powered |= enabled("Powered"),
                "org.bluez.Device1" if enabled("Connected") => names.push(
                    fields
                        .get("Alias")
                        .and_then(|v| <&str>::try_from(v).ok())
                        .unwrap_or("蓝牙设备")
                        .to_owned(),
                ),
                _ => (),
            }
        }
    }
    names.sort();
    Some(if !names.is_empty() {
        names.join(" · ")
    } else if powered {
        "未连接".into()
    } else {
        "已关闭".into()
    })
}

async fn changes(signals: &mut SelectAll<MessageStream>) -> Option<Changes> {
    let mut updates = Changes::default();
    while !updates.power && !updates.bluetooth {
        updates.record(&signals.next().await?.ok()?);
    }
    // Switching devices often updates several properties at once.
    sleep(Duration::from_millis(75)).await;
    while let Some(event) = signals.next().now_or_never() {
        updates.record(&event?.ok()?);
    }
    Some(updates)
}

pub fn watch(&device: &bool) -> impl Stream<Item = Msg> + use<> {
    stream::channel(2, async move |mut tx| {
        let mut last_power = None;
        let mut last_bt = None;
        loop {
            let mut active = async {
                let bus = Connection::system().await.ok()?;
                let signals = subscribe(&bus, device).await.ok()?;
                Some((bus, signals))
            }
            .await;
            let mut pending = Changes {
                power: true,
                bluetooth: device,
            };
            loop {
                if pending.power {
                    // Keep the existing system-battery and AC selection rules.
                    let value = super::power(Path::new("/sys/class/power_supply"));
                    if last_power.replace(value) != Some(value)
                        && tx.send(Msg::Battery(value)).await.is_err()
                    {
                        return;
                    }
                }
                if device && pending.bluetooth {
                    let value = match &active {
                        Some((bus, _)) => timeout(Duration::from_secs(2), bluetooth(bus))
                            .await
                            .ok()
                            .flatten(),
                        None => None,
                    };
                    if last_bt.as_ref() != Some(&value) {
                        last_bt = Some(value.clone());
                        if tx
                            .send(Msg::Island(Action::Bluetooth(value)))
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                }
                let Some((_, signals)) = &mut active else {
                    break;
                };
                let Some(change) = changes(signals).await else {
                    break;
                };
                pending = change;
            }
            sleep(Duration::from_secs(5)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn property(name: &str, key: &str, invalid: bool) -> Message {
        let mut values = HashMap::new();
        let mut invalidated = vec![];
        if invalid {
            invalidated.push(key);
        } else {
            values.insert(key, OwnedValue::from(true));
        }
        Message::signal("/", PROPERTIES, "PropertiesChanged")
            .unwrap()
            .build(&(name, values, invalidated))
            .unwrap()
    }
    #[test]
    fn only_visible_properties_trigger_reads() {
        let mut updates = Changes::default();
        updates.record(&property("org.bluez.Device1", "RSSI", false));
        updates.record(&property(
            "org.freedesktop.UPower.Device",
            "UpdateTime",
            false,
        ));
        assert_eq!(updates, Changes::default());
        updates.record(&property(
            "org.freedesktop.UPower.Device",
            "Percentage",
            true,
        ));
        assert!(updates.power && !updates.bluetooth);
        updates.record(&property("org.bluez.Device1", "Connected", false));
        assert!(updates.bluetooth);
    }

    #[tokio::test]
    async fn private_bus_filters_inactive_devices_and_reloads_services() {
        use tokio::{
            io::{AsyncBufReadExt, BufReader},
            process::Command,
        };
        // Isolate all fake services from the user's system and session buses.
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let address = BufReader::new(daemon.stdout.take().unwrap())
            .lines()
            .next_line()
            .await
            .unwrap()
            .unwrap();
        let connect = || {
            zbus::connection::Builder::address(address.as_str())
                .unwrap()
                .build()
        };
        let client = connect().await.unwrap();
        let service = connect().await.unwrap();
        let mut signals = subscribe(&client, false).await.unwrap();
        async fn next(streams: &mut SelectAll<MessageStream>) -> Changes {
            timeout(Duration::from_secs(2), changes(streams))
                .await
                .unwrap()
                .unwrap()
        }
        service.request_name(BLUEZ).await.unwrap();
        service.request_name(POWER).await.unwrap();
        let initial = next(&mut signals).await;
        assert!(initial.power && !initial.bluetooth);

        signals = subscribe(&client, true).await.unwrap();
        service.release_name(BLUEZ).await.unwrap();
        let lost = next(&mut signals).await;
        assert!(!lost.power && lost.bluetooth);
        service.request_name(BLUEZ).await.unwrap();
        let returned = next(&mut signals).await;
        assert_eq!(lost, returned);

        service
            .emit_signal(
                None::<&str>,
                "/org/freedesktop/UPower/devices/BAT0",
                PROPERTIES,
                "PropertiesChanged",
                &(
                    "org.freedesktop.UPower.Device",
                    HashMap::<String, OwnedValue>::new(),
                    vec!["State"],
                ),
            )
            .await
            .unwrap();
        assert_eq!(next(&mut signals).await, initial);
    }
}
