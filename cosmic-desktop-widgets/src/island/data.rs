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
    pub art: std::sync::Arc<str>,
    pub length: i64,
    pub position: Option<i64>,
    pub sampled: Option<std::time::Instant>,
    pub rate: f64,
    pub seek: Option<Track>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub bus: String,
    pub id: zbus::zvariant::OwnedObjectPath,
    pub length: i64,
}
impl Media {
    pub fn elapsed(&self, since: Duration) -> Option<i64> {
        let position = self.position?;
        let advance = if self.playing {
            (since.as_secs_f64() * self.rate * 1e6) as i64
        } else {
            0
        };
        Some(position.saturating_add(advance).clamp(0, self.length))
    }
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
        let length = meta
            .get("mpris:length")
            .and_then(|v| i64::try_from(v).ok())
            .unwrap_or(0)
            .max(0);
        let mut position = props.get("Position").and_then(|v| i64::try_from(v).ok());
        if length > 0
            && position.is_none()
            && let Ok(Ok(value)) = timeout(
                Duration::from_millis(350),
                proxy.call::<_, _, OwnedValue>("Get", &(PLAYER, "Position")),
            )
            .await
        {
            position = i64::try_from(value).ok();
        }
        let seek = meta
            .remove("mpris:trackid")
            .and_then(|v| zbus::zvariant::OwnedObjectPath::try_from(v).ok())
            .filter(|id| {
                can("CanSeek")
                    && length > 0
                    && id.as_str() != "/org/mpris/MediaPlayer2/TrackList/NoTrack"
            })
            .map(|track| Track {
                bus: id.to_string(),
                id: track,
                length,
            });
        players.push(Media {
            art: string(&meta, "mpris:artUrl").into(),
            length,
            position,
            sampled: Some(std::time::Instant::now()),
            seek,
            rate: props
                .get("Rate")
                .and_then(|v| f64::try_from(v).ok())
                .filter(|r| r.is_finite())
                .unwrap_or(1.),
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
// One listener for both the capsule and the full media tab. Install all match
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
    let seeked = MatchRule::builder()
        .msg_type(Type::Signal)
        .path(PATH)?
        .interface(PLAYER)?
        .member("Seeked")?
        .build();
    use cosmic::iced::futures::stream::select;
    Ok(select(
        MessageStream::for_match_rule(seeked, bus, Some(32)).await?,
        select(
            MessageStream::for_match_rule(owners, bus, Some(32)).await?,
            MessageStream::for_match_rule(properties, bus, Some(32)).await?,
        ),
    ))
}
pub fn playback() -> impl Stream<Item = Action> {
    use cosmic::iced::futures::{FutureExt, StreamExt};
    stream::channel(1, async move |mut sink| {
        loop {
            if let Ok(bus) = Connection::session().await
                && let Ok(mut signals) = media_signals(&bus).await
            {
                loop {
                    // Seeked may return to the very same position as our last sample.
                    if sink.send(Action::Players(media(&bus).await)).await.is_err() {
                        return;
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
pub enum Command {
    Transport(String, &'static str),
    Seek(Track, i64),
}
pub async fn control(command: Command) -> Action {
    let name = match &command {
        Command::Transport(bus, _) => bus,
        Command::Seek(track, _) => &track.bus,
    };
    let result = timeout(Duration::from_secs(2), async {
        let bus = Connection::session().await?;
        let p = Proxy::new(&bus, name.as_str(), PATH, PLAYER).await?;
        match &command {
            Command::Transport(_, method) => p.call::<_, _, ()>(*method, &()).await?,
            Command::Seek(track, target) => {
                p.call::<_, _, ()>(
                    "SetPosition",
                    &(&track.id, (*target).clamp(0, track.length)),
                )
                .await?
            }
        }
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
// ps reports lifetime CPU percentages in units of one core. Only use that
// estimate to fill a cold first frame, never as an interval measurement.
fn ps_percentages(output: &str, cores: usize) -> HashMap<u32, f32> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let value: f32 = fields.next()?.parse().ok()?;
            (value.is_finite() && value >= 0.).then_some((pid, value / cores.max(1) as f32))
        })
        .collect()
}
fn initial_cpu(uid: u32, cores: usize) -> HashMap<u32, f32> {
    std::process::Command::new("/usr/bin/ps")
        .env("LC_ALL", "C")
        .args(["-u", &uid.to_string(), "-o", "pid=,pcpu="])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| ps_percentages(&String::from_utf8_lossy(&out.stdout), cores))
        .unwrap_or_default()
}
impl Ranking {
    fn sample(&mut self, warm: bool) -> Option<Top> {
        use std::os::unix::fs::MetadataExt;
        let uid = fs::metadata("/proc/self").ok()?.uid();
        let stat_file = fs::read_to_string("/proc/stat").ok()?;
        let total = crate::monitor::cpu_times(&stat_file)?.0;
        let first = self.total == 0;
        let initial = if first && !warm {
            let cores = stat_file
                .lines()
                .skip(1)
                .take_while(|l| l.starts_with("cpu"))
                .count();
            initial_cpu(uid, cores)
        } else {
            HashMap::new()
        };
        let elapsed = total.saturating_sub(self.total);
        // SAFETY: sysconf takes a constant selector and no user pointers.
        let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
        let mut current = HashMap::new();
        let mut apps: HashMap<_, (f32, u64)> = HashMap::new();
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
            if first {
                usage.0 += initial.get(&pid).copied().unwrap_or_default();
            } else if elapsed > 0
                && let Some(prev) = self.ticks.get(&key)
            {
                usage.0 += time.saturating_sub(*prev) as f32 * 100. / elapsed as f32;
            }
            usage.1 += pages * page;
        }
        let ready = !initial.is_empty() || (!first && elapsed > 0);
        self.total = total;
        self.ticks = current;
        // Keep the cached ranking on screen until we have fresh deltas.
        if warm && first {
            return None;
        }
        let mut top = Top::default();
        for (path, (percent, ram)) in apps {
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
                top.cpu.push((name.clone(), percent));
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
pub fn watch(&(tab, warm): &(Tab, bool)) -> impl Stream<Item = Action> + use<> {
    stream::channel(1, async move |mut sink| {
        let mut rank = Ranking::default();
        let mut bus = None;
        loop {
            let delay = match tab {
                Tab::Apps if rank.total == 0 => Duration::from_millis(500),
                Tab::Apps => Duration::from_secs(2),
                Tab::Device => Duration::from_secs(5),
                _ => return,
            };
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
                    Some(Action::Equipment(bt, total))
                }
                Tab::Apps => {
                    let Ok((r, top)) = tokio::task::spawn_blocking(move || {
                        let top = rank.sample(warm);
                        (rank, top)
                    })
                    .await
                    else {
                        return;
                    };
                    rank = r;
                    top.map(Action::Ranking)
                }
                Tab::Clips | Tab::Media => return,
            };
            if let Some(update) = update
                && sink.send(update).await.is_err()
            {
                return;
            }
            tokio::time::sleep(delay).await;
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
    fn ps_normalizes_multicore_processes_and_skips_bad_rows() {
        let values = ps_percentages("   21  160.0\n  24  0.8\n bad\n22 NaN\n23 -1.0", 8);
        assert_eq!(values, HashMap::from([(21, 20.), (24, 0.1)]));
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

#[test]
fn progress_follows_rate_and_stops_at_track_boundaries() {
    let mut player = Media {
        playing: true,
        rate: 1.5,
        position: Some(2_000_000),
        length: 6_000_000,
        ..Default::default()
    };
    let sec = Duration::from_secs(1);
    assert_eq!(player.elapsed(sec), Some(3_500_000));
    assert_eq!(player.elapsed(sec * 10), Some(6_000_000));
    player.rate = -1.;
    assert_eq!(player.elapsed(sec * 10), Some(0));
    player.playing = false;
    assert_eq!(player.elapsed(sec * 10), Some(2_000_000));
    player.position = None;
    assert_eq!(player.elapsed(sec), None);
}
