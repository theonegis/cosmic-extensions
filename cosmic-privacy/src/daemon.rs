use crate::{devices, media::Graph, model::*, portal::Portal};
use nix::libc;
use nix::sys::socket::{self, ControlMessageOwned, MsgFlags};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, BufReader, IoSliceMut},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::net::UnixDatagram,
    },
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use tokio::{io::unix::AsyncFd, sync::mpsc, task::JoinSet};

pub type Tx = mpsc::Sender<Event>;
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
    let _ = tx.blocking_send(Event::Ready(source));
    for data in serde_json::Deserializer::from_reader(stream).into_iter::<Value>() {
        let Ok(data) = data else { break };
        let event = if source == "PipeWire" {
            graph.apply(&data);
            Event::Graph(graph.items())
        } else {
            if let Some(shot) = portal.process(&data) {
                let _ = tx.blocking_send(Event::Pulse(shot));
            }
            Event::Portal(portal.items())
        };
        if tx.blocking_send(event).is_err() {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}
fn clear_requests(tx: &Tx) -> io::Result<()> {
    let path = runtime().join("events");
    let _ = fs::remove_file(&path);
    let sock = UnixDatagram::bind(path)?;
    socket::setsockopt(&sock, socket::sockopt::PassCred, &true)?;
    let _ = tx.blocking_send(Event::Ready("历史记录"));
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
            let _ = tx.blocking_send(Event::Clear);
        }
    }
}
fn retry(tx: Tx, name: &'static str, run: impl Fn(&Tx) -> io::Result<()> + Send + 'static) {
    thread::spawn(move || {
        loop {
            let _ = run(&tx);
            if tx.blocking_send(Event::Unavailable(name)).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(5))
        }
    });
}
// A pidfd stays tied to the original process even if Linux reuses its PID.
// Drop all outstanding waits when the portal publishes a new session list.
#[derive(Default)]
struct Owners {
    waits: JoinSet<io::Result<u32>>,
    fallback: bool,
}
impl Owners {
    fn track(&mut self, items: &[Item]) {
        *self = Self::default();
        for pid in items
            .iter()
            .map(|i| i.pid)
            .filter(|p| *p != 0)
            .collect::<BTreeSet<_>>()
        {
            // SAFETY: successful pidfd_open returns a new, owned descriptor.
            let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0u32) };
            if fd < 0 {
                self.fallback = true;
                continue;
            }
            let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
            self.waits.spawn(async move {
                let fd = AsyncFd::new(fd)?;
                let _ready = fd.readable().await?;
                Ok(pid)
            });
        }
    }
    fn delay(&self, state: &Tracker, at: u64) -> Option<Duration> {
        state
            .pulses
            .values()
            .map(|(_, expiry)| expiry.saturating_sub(at))
            .chain(self.fallback.then_some(30))
            .min()
            .map(Duration::from_secs)
    }
}

pub fn run() -> io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(listen())
}
async fn listen() -> io::Result<()> {
    let dir = runtime();
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("monitor.lock"))?;
    lock.try_lock().map_err(io::Error::other)?;
    let (tx, mut rx) = mpsc::channel(128);
    let mut owners = Owners::default();
    let mut state = Tracker::default();
    // A live upgrade can retain the private runtime directory for handover.
    // Only carry completed activities over. Rebuild live streams from events.
    if let Ok(previous) = Snapshot::read() {
        state.last.recent = previous.recent;
        state.last.recent.truncate(20);
    }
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
    retry(tx, "历史记录", clear_requests);
    let mut unavailable = BTreeSet::new();
    loop {
        let at = now();
        let mut clear = false;
        let delay = owners.delay(&state, at);
        let event = tokio::select! {
            event = rx.recv() => Some(event.ok_or_else(||io::Error::other("watchers stopped"))?),
            _ = tokio::time::sleep(delay.unwrap_or_default()), if delay.is_some() => None,
            result = owners.waits.join_next(), if !owners.waits.is_empty() => {
                match result {
                    Some(Ok(Ok(pid))) => {
                        if let Some(items) = state.sources.get_mut("Portal") {
                            items.retain(|i| i.pid != pid);
                        }
                    }
                    _ => owners.fallback = true,
                }
                None
            }
        };
        match event {
            Some(Event::Devices(items)) => {
                unavailable.remove("V4L2");
                state.sources.insert("V4L2", items);
            }
            Some(Event::Graph(items)) => {
                state.sources.insert("PipeWire", items);
            }
            Some(Event::Portal(items)) => {
                owners.track(&items);
                state.sources.insert("Portal", items);
            }
            Some(Event::Pulse(item)) => {
                state.pulse(item, now());
            }
            Some(Event::Clear) => {
                state.last.recent.clear();
                clear = true;
            }
            Some(Event::Unavailable(key)) => {
                if key == "Portal" {
                    owners = Owners::default();
                }
                unavailable.insert(key);
                state.sources.remove(key);
            }
            Some(Event::Ready(key)) => {
                unavailable.remove(key);
            }
            None => {}
        }
        if owners.fallback
            && let Some(items) = state.sources.get_mut("Portal")
        {
            items.retain(|i| {
                i.pid == 0 || std::path::Path::new(&format!("/proc/{}", i.pid)).exists()
            });
            if items.iter().all(|i| i.pid == 0) {
                owners = Owners::default();
            }
        }
        if state.update(now(), unavailable.iter().map(|s| s.to_string()).collect()) || clear {
            state.last.publish()?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn idle_has_no_deadline_and_exit_is_immediate() {
        let mut owners = Owners::default();
        let mut state = Tracker::default();
        assert_eq!(owners.delay(&state, 0), None);
        let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
        let item = Item::new(Kind::Screen, "test", child.id(), "Portal");
        owners.track(&[item.clone(), item.clone()]);
        assert_eq!(owners.waits.len(), 1);
        assert_eq!(owners.delay(&state, 0), None);
        child.stdin.take();
        let result = tokio::time::timeout(Duration::from_secs(2), owners.waits.join_next()).await;
        child.wait().unwrap();
        assert_eq!(result.unwrap().unwrap().unwrap().unwrap(), child.id());
        owners.fallback = true;
        assert_eq!(owners.delay(&state, 0), Some(Duration::from_secs(30)));
        state.pulse(item, 100);
        assert_eq!(owners.delay(&state, 103), Some(Duration::from_secs(2)));
        owners.track(&[]);
        state.update(105, vec![]);
        assert_eq!(owners.delay(&state, 105), None);
    }
}
