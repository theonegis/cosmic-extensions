use crate::{devices, media::Graph, model::*, portal::Portal};
use nix::sys::socket::{self, ControlMessageOwned, MsgFlags};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, BufReader, IoSliceMut},
    os::{fd::AsRawFd, unix::net::UnixDatagram},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, SyncSender},
    thread,
    time::Duration,
};

pub type Tx = SyncSender<Event>;
pub enum Event {
    Devices(Vec<Item>),
    Graph(Vec<Item>),
    Portal(Vec<Item>),
    Pulse(Item),
    Unavailable(&'static str),
    Ready(&'static str),
    Clear,
}
fn monitor(tx: &Tx, source: &'static str, mut cmd: Command) -> io::Result<()> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let stream = BufReader::new(child.stdout.take().unwrap());
    let mut graph = Graph::default();
    let mut portal = Portal::default();
    let _ = tx.send(Event::Ready(source));
    for data in serde_json::Deserializer::from_reader(stream).into_iter::<Value>() {
        let Ok(data) = data else { break };
        let event = if source == "PipeWire" {
            graph.apply(&data);
            Event::Graph(graph.items())
        } else {
            if let Some(shot) = portal.process(&data) {
                let _ = tx.send(Event::Pulse(shot));
            }
            Event::Portal(portal.items())
        };
        if tx.send(event).is_err() {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}
fn compositor_events(tx: &Tx) -> io::Result<()> {
    let path = runtime().join("events");
    let _ = fs::remove_file(&path);
    let sock = UnixDatagram::bind(path)?;
    socket::setsockopt(&sock, socket::sockopt::PassCred, &true)?;
    let _ = tx.send(Event::Ready("COSMIC"));
    let bin = PathBuf::from(std::env::var_os("HOME").unwrap())
        .join(".local/lib/blur-app-shell/cosmic-comp");
    let replaced = PathBuf::from(format!("{} (deleted)", bin.display()));
    let own = std::env::current_exe()?;
    let mut buf = [0u8; 256];
    let mut cmsg = nix::cmsg_space!(socket::UnixCredentials);
    loop {
        let mut io = [IoSliceMut::new(&mut buf)];
        let msg = socket::recvmsg::<()>(
            sock.as_raw_fd(),
            &mut io,
            Some(&mut cmsg),
            MsgFlags::empty(),
        )?;
        let Some(ControlMessageOwned::ScmCredentials(cred)) = msg.cmsgs()?.next() else {
            continue;
        };
        if cred.uid() != nix::unistd::getuid().as_raw() {
            continue;
        }
        let Ok(sender) = fs::read_link(format!("/proc/{}/exe", cred.pid())) else {
            continue;
        };
        let len = msg.bytes;
        let Ok(s) = std::str::from_utf8(&buf[..len]) else {
            continue;
        };
        if sender == own && s == "clear" {
            let _ = tx.send(Event::Clear);
            continue;
        }
        if sender != bin && sender != Path::new("/usr/bin/cosmic-comp") && sender != replaced {
            continue;
        }
        if let Some(item) = native(s) {
            let _ = tx.send(Event::Pulse(item));
        }
    }
}
// Only skip known preview executables. A matching process name alone is insufficient.
fn is_preview(path: &Path, home: &Path) -> bool {
    let Some(raw) = path.to_str() else {
        return false;
    };
    let path = Path::new(raw.strip_suffix(" (deleted)").unwrap_or(raw));
    matches!(
        path.to_str(),
        Some(
            "/usr/libexec/xdg-desktop-portal-cosmic"
                | "/usr/bin/cosmic-workspaces"
                | "/usr/bin/cosmic-applet-workspaces"
                | "/usr/bin/cosmic-panel"
                | "/usr/bin/cosmic-applet-app-list"
        )
    ) || matches!(
        path.strip_prefix(home).ok().and_then(Path::to_str),
        Some(
            ".local/bin/cosmic-switcher"
                | ".local/lib/cosmic-icon-fix/cosmic-workspaces"
                | ".local/lib/cosmic-panel-ime/cosmic-panel"
        )
    )
}
#[test]
fn preview_paths() {
    let home = Path::new("/home/demo");
    assert!(is_preview(
        Path::new("/home/demo/.local/bin/cosmic-switcher (deleted)"),
        home
    ));
    assert!(is_preview(
        Path::new("/usr/libexec/xdg-desktop-portal-cosmic"),
        home
    ));
    assert!(!is_preview(Path::new("/opt/other/cosmic-switcher"), home));
}
fn native(s: &str) -> Option<Item> {
    let mut parts = s.splitn(3, ' ');
    let event = parts.next()?;
    let pid = parts.next()?.parse().ok()?;
    let app = executable(pid).unwrap_or_else(|| parts.next().unwrap_or_default().to_string());
    let (kind, via) = match event {
        "capture" => {
            // Portal backend previews aren't user screenshots. Its successful
            // requests and sessions are attributed separately by the portal.
            if let Ok(path) = fs::read_link(format!("/proc/{pid}/exe"))
                && let Some(home) = std::env::var_os("HOME")
                && is_preview(&path, Path::new(&home))
            {
                return None;
            }
            (Kind::Shot, "Wayland · 画面已捕获")
        }
        "shot" => (Kind::Shot, "COSMIC · 窗口截图"),
        "ei" => (Kind::Control, "libei · 客户端自报"),
        "keyboard" => (Kind::Control, "Wayland · 虚拟键盘"),
        _ => return None,
    };
    Some(Item::new(kind, &app, pid, via))
}
fn retry(tx: Tx, name: &'static str, run: impl Fn(&Tx) -> io::Result<()> + Send + 'static) {
    thread::spawn(move || {
        loop {
            let _ = run(&tx);
            if tx.send(Event::Unavailable(name)).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(5))
        }
    });
}
pub fn run() -> io::Result<()> {
    let dir = runtime();
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("monitor.lock"))?;
    lock.try_lock().map_err(io::Error::other)?;
    let (tx, rx) = mpsc::sync_channel(128);
    let mut state = Tracker::default();
    state.last.publish()?;
    retry(tx.clone(), "PipeWire", |tx| {
        let mut cmd = Command::new("/usr/bin/pw-dump");
        cmd.args(["-m", "-N"]);
        monitor(tx, "PipeWire", cmd)
    });
    retry(tx.clone(), "Portal", |tx| {
        monitor(tx, "Portal", crate::portal::monitor())
    });
    retry(tx.clone(), "V4L2", devices::watch);
    retry(tx, "COSMIC", compositor_events);
    let mut unavailable = BTreeSet::new();
    loop {
        let at = now();
        let mut clear = false;
        let wait = state
            .pulses
            .values()
            .map(|(_, expiry)| expiry.saturating_sub(at))
            .min()
            .unwrap_or(30)
            .min(30);
        match rx.recv_timeout(Duration::from_secs(wait)) {
            Ok(Event::Devices(items)) => {
                unavailable.remove("V4L2");
                state.sources.insert("V4L2", items);
            }
            Ok(Event::Graph(items)) => {
                state.sources.insert("PipeWire", items);
            }
            Ok(Event::Portal(items)) => {
                state.sources.insert("Portal", items);
            }
            Ok(Event::Pulse(item)) => {
                state.pulse(item, now());
            }
            Ok(Event::Clear) => {
                state.last.recent.clear();
                clear = true;
            }
            Ok(Event::Unavailable(key)) => {
                unavailable.insert(key);
                state.sources.remove(key);
            }
            Ok(Event::Ready(key)) => {
                unavailable.remove(key);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("watchers stopped"));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(items) = state.sources.get_mut("Portal") {
            items.retain(|i| {
                i.pid == 0 || std::path::Path::new(&format!("/proc/{}", i.pid)).exists()
            });
        }
        if state.update(now(), unavailable.iter().map(|s| s.to_string()).collect()) || clear {
            state.last.publish()?
        }
    }
}
