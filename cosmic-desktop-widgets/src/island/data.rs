// Device and process samplers are active only on their respective tabs.
use super::{Action, Tab};
mod resolver {
    mod cosmic {
        pub mod desktop {
            pub use freedesktop_desktop_entry as fde;
        }
    }
    include!("../../../cosmic-icon-fix/resolver.rs");
}
use cosmic::iced::{
    futures::{SinkExt, Stream},
    stream,
};
use resolver::DesktopInfo;
use std::{collections::HashMap, fs, path::Path, time::Duration};
use tokio::time::timeout;
use zbus::{Connection, Proxy, zvariant::OwnedValue};

pub fn bytes(n: u64) -> String {
    let mut n = n as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if n < 1000. {
            return format!("{n:.1} {unit}");
        }
        n /= 1000.;
    }
    format!("{n:.1} TB")
}

fn traffic(db: &rusqlite::Connection, day: i32) -> Option<[u64; 2]> {
    db.query_row(
        "SELECT SUM(down),SUM(up) FROM usage_hours WHERE day=?1 AND direct=0",
        [day],
        |r| Ok([r.get(0)?, r.get(1)?]),
    )
    .ok()
}
fn today() -> Option<[u64; 2]> {
    let path = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|v| v.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| Path::new(&p).join(".local/share")))?;
    let db = rusqlite::Connection::open_with_flags(
        path.join("com.follow.clash/usage.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    db.busy_timeout(Duration::from_millis(80)).ok()?;
    traffic(
        &db,
        chrono::Local::now()
            .format("%Y%m%d")
            .to_string()
            .parse()
            .ok()?,
    )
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

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Media {
    pub bus: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub controls: [bool; 3],
}
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
type Properties = HashMap<String, OwnedValue>;
async fn media(bus: &Connection) -> Vec<Media> {
    let mut players = vec![];
    let Ok(dbus) = zbus::fdo::DBusProxy::new(bus).await else {
        return players;
    };
    for id in dbus.list_names().await.unwrap_or_default() {
        let Some(name) = id.as_str().strip_prefix("org.mpris.MediaPlayer2.") else {
            continue;
        };
        if name == "playerctld" {
            continue;
        }
        let Ok(proxy) = Proxy::new(bus, id.as_str(), PATH, "org.freedesktop.DBus.Properties").await
        else {
            continue;
        };
        let Ok(Ok(props)) = timeout(
            Duration::from_millis(450),
            proxy.call::<_, _, Properties>("GetAll", &(PLAYER,)),
        )
        .await
        else {
            continue;
        };
        let string = |map: &Properties, k: &str| {
            map.get(k)
                .and_then(|v| <&str>::try_from(v).ok())
                .unwrap_or("")
                .to_string()
        };
        let playing = string(&props, "PlaybackStatus") == "Playing";
        let can = |k: &str| {
            props
                .get(k)
                .and_then(|v| bool::try_from(v).ok())
                .unwrap_or(false)
        };
        let controls = [
            can("CanGoPrevious"),
            can(if playing { "CanPause" } else { "CanPlay" }),
            can("CanGoNext"),
        ];
        let mut meta = props
            .get("Metadata")
            .and_then(|m| m.try_clone().ok())
            .and_then(|v| Properties::try_from(v).ok())
            .unwrap_or_default();
        let artist = meta
            .remove("xesam:artist")
            .and_then(|v| Vec::<String>::try_from(v).ok())
            .unwrap_or_default()
            .join(" · ");
        let title = string(&meta, "xesam:title");
        players.push(Media {
            bus: id.to_string(),
            title: if title.is_empty() { name.into() } else { title },
            artist,
            playing,
            controls,
        });
    }
    players.sort_by_key(|m| (!m.playing, m.bus.clone()));
    players
}
// One listener for both the capsule and the full media tab. Install both match
// rules before enumerating players so a change during discovery is not lost.
async fn media_signals(
    bus: &Connection,
) -> zbus::Result<impl Stream<Item = zbus::Result<zbus::Message>> + use<>> {
    use zbus::{MatchRule, MessageStream, message::Type};
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg0ns("org.mpris.MediaPlayer2")?
        .build();
    let properties = MatchRule::builder()
        .msg_type(Type::Signal)
        .path(PATH)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .arg(0, PLAYER)?
        .build();
    Ok(cosmic::iced::futures::stream::select(
        MessageStream::for_match_rule(owners, bus, Some(32)).await?,
        MessageStream::for_match_rule(properties, bus, Some(32)).await?,
    ))
}
pub fn playback() -> impl Stream<Item = Action> {
    use cosmic::iced::futures::{FutureExt, StreamExt};
    stream::channel(1, async move |mut sink| {
        loop {
            if let Ok(bus) = Connection::session().await
                && let Ok(mut signals) = media_signals(&bus).await
            {
                let mut last = None;
                loop {
                    let players = media(&bus).await;
                    if last.as_ref() != Some(&players) {
                        last = Some(players.clone());
                        if sink.send(Action::Players(players)).await.is_err() {
                            return;
                        }
                    }
                    if !matches!(signals.next().await, Some(Ok(_))) {
                        break;
                    }
                    // Combine track, transport and artwork updates from one change.
                    tokio::time::sleep(Duration::from_millis(70)).await;
                    while matches!(signals.next().now_or_never(), Some(Some(Ok(_)))) {}
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    })
}
pub async fn control(name: String, method: &'static str) -> Action {
    let result = timeout(Duration::from_secs(2), async {
        let bus = Connection::session().await?;
        let p = Proxy::new(&bus, name.as_str(), PATH, PLAYER).await?;
        p.call::<_, _, ()>(method, &()).await?;
        tokio::time::sleep(Duration::from_millis(100)).await;
        Ok::<_, zbus::Error>(media(&bus).await)
    })
    .await;
    match result {
        Ok(Ok(players)) => Action::Players(players),
        _ => Action::Feedback("播放器无响应"),
    }
}

#[derive(Default, Clone, Debug)]
pub struct Top {
    pub icons: HashMap<String, DesktopInfo>,
    pub cpu: Vec<(String, f32)>,
    pub ram: Vec<(String, u64)>,
}
#[derive(Default)]
struct Ranking {
    icons: HashMap<String, DesktopInfo>,
    theme: String,
    total: u64,
    ticks: HashMap<(u32, u64), u64>,
}
fn stat(line: &str) -> Option<(u64, u64, u64)> {
    let mut parts = line.rsplit_once(") ")?.1.split_whitespace();
    let user: u64 = parts.nth(11)?.parse().ok()?;
    let sys: u64 = parts.next()?.parse().ok()?;
    let start = parts.nth(6)?.parse().ok()?;
    let pages = parts.nth(1)?.parse().ok()?;
    Some((start, user + sys, pages))
}
impl Ranking {
    fn sample(&mut self) -> Option<Top> {
        use std::os::unix::fs::MetadataExt;
        let uid = fs::metadata("/proc/self").ok()?.uid();
        let total = crate::monitor::cpu_times(&fs::read_to_string("/proc/stat").ok()?)?.0;
        let elapsed = total.saturating_sub(self.total);
        // SAFETY: sysconf takes a constant selector and no user pointers.
        let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
        let mut current = HashMap::new();
        let mut apps: HashMap<_, (u64, u64)> = HashMap::new();
        for entry in fs::read_dir("/proc").ok()?.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let p = entry.path();
            if !entry.metadata().is_ok_and(|m| m.uid() == uid) {
                continue;
            }
            let Some((start, time, pages)) = fs::read_to_string(p.join("stat"))
                .ok()
                .and_then(|v| stat(&v))
            else {
                continue;
            };
            let Ok(exe) = fs::read_link(p.join("exe")) else {
                continue;
            };
            let key = (pid, start);
            current.insert(key, time);
            let usage = apps.entry(exe).or_default();
            usage.0 += time.saturating_sub(*self.ticks.get(&key).unwrap_or(&time));
            usage.1 += pages * page;
        }
        let ready = self.total > 0 && elapsed > 0;
        self.total = total;
        self.ticks = current;
        let mut top = Top::default();
        for (path, (time, ram)) in apps {
            let Some(n) = path.file_name() else { continue };
            let name = match path.to_str() {
                Some("/opt/google/chrome/chrome") => "google-chrome".to_string(),
                Some("/opt/warpdotdev/warp-terminal/warp") => "dev.warp.Warp".to_string(),
                _ => n
                    .to_string_lossy()
                    .trim_end_matches(" (deleted)")
                    .to_string(),
            };
            if ready {
                top.cpu
                    .push((name.clone(), time as f32 * 100. / elapsed as f32));
            }
            top.ram.push((name, ram))
        }
        top.cpu
            .sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        top.ram.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        top.cpu.truncate(3);
        top.ram.truncate(3);
        let theme = cosmic::icon_theme::default();
        if theme != self.theme {
            self.icons.clear();
            self.theme = theme;
        }
        let ids = top
            .cpu
            .iter()
            .map(|x| &x.0)
            .chain(top.ram.iter().map(|x| &x.0))
            .collect::<Vec<_>>();
        let missing: std::collections::HashSet<_> = ids
            .iter()
            .filter(|id| !self.icons.contains_key(**id))
            .map(|id| (*id).clone())
            .collect();
        if !missing.is_empty() {
            self.icons.extend(resolver::lookup(missing, &self.theme));
        }
        for id in ids {
            if let Some(info) = self.icons.get(id) {
                top.icons.insert(id.clone(), info.clone());
            }
        }
        Some(top)
    }
}
pub fn watch(tab: &Tab) -> impl Stream<Item = Action> + use<> {
    let tab = *tab;
    stream::channel(1, async move |mut sink| {
        let mut rank = Ranking::default();
        let mut bus = None;
        loop {
            let update = match tab {
                Tab::Device => {
                    let total = tokio::task::spawn_blocking(today).await.ok().flatten();
                    let bt = timeout(Duration::from_secs(2), async {
                        if bus.is_none() {
                            bus = Connection::system().await.ok()
                        }
                        bluetooth(bus.as_ref()?).await
                    })
                    .await
                    .ok()
                    .flatten();
                    Action::Equipment(bt, total)
                }
                Tab::Apps => {
                    let Ok((r, top)) = tokio::task::spawn_blocking(move || {
                        let top = rank.sample();
                        (rank, top)
                    })
                    .await
                    else {
                        return;
                    };
                    rank = r;
                    Action::Ranking(top.unwrap_or_default())
                }
                Tab::Clips | Tab::Media => return,
            };
            if sink.send(update).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(if tab == Tab::Device { 5 } else { 2 })).await;
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_direct_and_other_days() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE usage_hours(day,direct,up,down); INSERT INTO usage_hours VALUES(1,0,3,7),(1,0,1,1),(1,1,99,99),(2,0,99,99);").unwrap();
        assert_eq!(traffic(&db, 1), Some([8, 4]));
        assert_eq!(traffic(&db, 3), None);
    }
    #[test]
    fn handles_parens_in_process_name() {
        assert_eq!(
            stat("123 (hello ) here) S 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24"),
            Some((22, 29, 24))
        );
        assert_eq!(stat("broken"), None);
    }
}

#[test]
#[ignore = "Requires local FlClash, BlueZ and audio services"]
fn live_devices() {
    assert!(today().is_some());
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let bus = Connection::system().await.unwrap();
            assert!(bluetooth(&bus).await.is_some());
            let audio = crate::status::audio::snapshot().await;
            assert!(audio.input.is_some() && audio.output.is_some());
        });
}
