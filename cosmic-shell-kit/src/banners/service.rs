// SPDX-License-Identifier: GPL-3.0-only
use super::{
    Message,
    model::{Banner, PANELS, Policy, Store},
};
use crate::notify::Payload;
use cosmic::{cosmic_config::Config, iced::futures::channel::mpsc as ui};
use std::{
    collections::HashMap,
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
};
use tokio::{
    sync::{mpsc, oneshot},
    time::{self, Duration, Instant},
};
use zbus::{
    Connection, connection::Builder, fdo, object_server::SignalEmitter, zvariant::OwnedValue,
};
const BUS: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const APPLET: &str = "/com/system76/NotificationsApplet";
const SOCKET: &str = "/com/system76/NotificationsSocket";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub type Tx = mpsc::Sender<Request>;
#[derive(Debug)]
pub enum Request {
    Post(Payload, oneshot::Sender<u32>),
    Close(u32, u32),
    Refresh,
    Peer(Connection),
    Replay(Connection),
    Invoke(u32, String),
    Activated(u32, u64, String, Option<String>),
}
struct Server(Tx);
fn failed(e: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}
#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec![
            "body",
            "icon-static",
            "persistence",
            "actions",
            "action-icons",
            "body-markup",
            "body-hyperlinks",
            "sound",
        ]
    }
    #[zbus(out_args("name", "vendor", "version", "spec_version"))]
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("COSMIC Shell Kit", "DAM", env!("CARGO_PKG_VERSION"), "1.2")
    }
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> fdo::Result<u32> {
        if body.len() > 1_048_576 || actions.len() > 256 || actions.iter().any(|s| s.len() > 4096) {
            return Err(fdo::Error::LimitsExceeded("notification too large".into()));
        }
        let (tx, rx) = oneshot::channel();
        self.0
            .send(Request::Post(
                (
                    app_name,
                    replaces_id,
                    app_icon,
                    summary,
                    body,
                    actions,
                    hints,
                    expire_timeout,
                ),
                tx,
            ))
            .await
            .map_err(failed)?;
        rx.await.map_err(failed)
    }
    async fn close_notification(&self, id: u32) -> fdo::Result<()> {
        self.0.send(Request::Close(id, 3)).await.map_err(failed)
    }
    #[zbus(signal)]
    async fn notification_closed(e: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn activation_token(
        e: &SignalEmitter<'_>,
        id: u32,
        activation_token: &str,
    ) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn action_invoked(e: &SignalEmitter<'_>, id: u32, action_key: &str) -> zbus::Result<()>;
}
struct Socket(Tx);
struct Applet(Tx);
fn peer(s: UnixStream) -> Result<Builder<'static>> {
    s.set_nonblocking(true)?;
    Ok(Builder::unix_stream(tokio::net::UnixStream::from_std(s)?)
        .p2p()
        .server(zbus::Guid::generate())?)
}
#[zbus::interface(name = "com.system76.NotificationsSocket")]
impl Socket {
    async fn get_fd(&self) -> fdo::Result<zbus::zvariant::OwnedFd> {
        let (a, b) = UnixStream::pair().map_err(failed)?;
        b.set_nonblocking(true).map_err(failed)?;
        let tx = self.0.clone();
        let builder = peer(a)
            .map_err(failed)?
            .serve_at(APPLET, Applet(tx.clone()))
            .map_err(failed)?;
        tokio::spawn(async move {
            if let Ok(Ok(c)) = time::timeout(Duration::from_secs(15), builder.build()).await {
                let _ = tx.send(Request::Peer(c)).await;
            }
        });
        Ok(OwnedFd::from(b).into())
    }
}
#[zbus::interface(name = "com.system76.NotificationsApplet")]
impl Applet {
    async fn invoke_action(&self, id: u32, action: String) -> fdo::Result<()> {
        self.0
            .send(Request::Invoke(id, action))
            .await
            .map_err(failed)
    }
    async fn sync_history(&self, #[zbus(connection)] conn: &Connection) -> fdo::Result<()> {
        self.0
            .send(Request::Replay(conn.clone()))
            .await
            .map_err(failed)
    }
    #[allow(clippy::too_many_arguments)]
    #[zbus(signal)]
    async fn notify(
        e: &SignalEmitter<'_>,
        app: &str,
        id: u32,
        icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<&str>,
        hints: HashMap<&str, OwnedValue>,
        timeout: i32,
    ) -> zbus::Result<()>;
}
async fn send_notice(peer: &Connection, card: &Banner) -> zbus::Result<()> {
    let n = &card.n;
    let actions = n
        .actions
        .iter()
        .flat_map(|(k, v)| [k.as_str(), v.as_str()])
        .collect();
    let emitter = SignalEmitter::new(peer, APPLET)?;
    Applet::notify(
        &emitter,
        &n.app,
        n.id,
        "",
        &n.summary,
        &card.markup,
        actions,
        HashMap::new(),
        -1,
    )
    .await
}
async fn panel(s: UnixStream, tx: Tx) -> Result<Connection> {
    Ok(peer(s)?.serve_at(SOCKET, Socket(tx))?.build().await?)
}
pub fn inherited() -> Option<UnixStream> {
    let fd = std::env::var("DAEMON_NOTIFICATIONS_FD")
        .ok()?
        .parse::<i32>()
        .ok()?;
    if fd < 3
        || !std::fs::read_link(format!("/proc/self/fd/{fd}"))
            .ok()?
            .as_os_str()
            .as_encoded_bytes()
            .starts_with(b"socket:")
    {
        return None;
    }
    // cosmic-session transfers ownership to this process. Duplicate once with
    // CLOEXEC before the UI, D-Bus and any sound helpers open descriptors.
    let source = unsafe { UnixStream::from_raw_fd(fd) };
    source.try_clone().ok()
}
async fn closed(bus: &Connection, id: u32, reason: u32) -> zbus::Result<()> {
    Server::notification_closed(&SignalEmitter::new(bus, PATH)?, id, reason).await
}
fn play(card: &Banner) {
    if let Some(path) = &card.sound
        && let Ok(mut child) = std::process::Command::new("/usr/bin/paplay")
            .arg(path)
            .spawn()
    {
        std::thread::spawn(move || child.wait());
    }
}
async fn run(out: ui::UnboundedSender<Message>, socket: Option<UnixStream>) -> Result<()> {
    let (tx, mut rx) = mpsc::channel(128);
    let bus = Builder::session()?
        .serve_at(PATH, Server(tx.clone()))?
        .name(BUS)?
        .build()
        .await?;
    let _panel = socket.map(|s| {
        let sender = tx.clone();
        tokio::spawn(async move {
            match panel(s, sender).await {
                Ok(c) => {
                    let _connection = c;
                    std::future::pending::<()>().await;
                }
                Err(e) => eprintln!("notification panel connection: {e}"),
            }
        })
    });
    let _watchers = PANELS
        .into_iter()
        .chain(["com.system76.CosmicNotifications"])
        .filter_map(|name| {
            let sender = tx.clone();
            Config::new(name, 1)
                .ok()?
                .watch(move |_, _| {
                    let _ = sender.try_send(Request::Refresh);
                })
                .ok()
        })
        .collect::<Vec<_>>();
    let mut store = Store {
        policy: Policy::read(),
        ..Default::default()
    };
    let mut peers: Vec<Connection> = vec![];
    out.unbounded_send(Message::Ready(tx))?;
    loop {
        let next = store.entries.iter().filter_map(|e| e.deadline).min();
        let timer = async {
            if let Some(t) = next {
                time::sleep_until(t).await
            } else {
                std::future::pending().await
            }
        };
        let event = tokio::select! {
            _=timer=>None, msg=rx.recv()=>Some(msg.ok_or("UI disconnected")?)
        };
        match event {
            Some(Request::Refresh) => {
                store.policy = Policy::read();
                if store.policy.muted {
                    for entry in &mut store.entries {
                        entry.shown = false;
                        if entry.card.transient {
                            entry.deadline = Some(Instant::now());
                        }
                    }
                }
            }
            Some(Request::Peer(c)) => {
                peers.push(c);
                continue;
            }
            Some(Request::Replay(c)) => {
                for e in store.entries.iter().rev().filter(|e| !e.card.transient) {
                    if !matches!(
                        time::timeout(Duration::from_millis(500), send_notice(&c, &e.card)).await,
                        Ok(Ok(()))
                    ) {
                        break;
                    }
                }
                continue;
            }
            Some(Request::Post(payload, reply)) => {
                let replacing = store.get(payload.1).is_some_and(|e| !e.card.transient);
                let (card, evicted) = store.insert(payload);
                let _ = reply.send(card.n.id);
                if let Some(id) = evicted {
                    closed(&bus, id, 1).await?;
                }
                if !store.policy.muted {
                    play(&card)
                }
                if !card.transient {
                    for i in (0..peers.len()).rev() {
                        if !matches!(
                            time::timeout(
                                Duration::from_millis(500),
                                send_notice(&peers[i], &card)
                            )
                            .await,
                            Ok(Ok(()))
                        ) {
                            drop(peers.swap_remove(i));
                        }
                    }
                } else if replacing {
                    for c in &peers {
                        let _ = c
                            .emit_signal(
                                None::<&str>,
                                APPLET,
                                "com.system76.NotificationsApplet",
                                "Forget",
                                &(card.n.id,),
                            )
                            .await;
                    }
                }
                if card.transient && store.policy.muted {
                    store.remove(card.n.id);
                    closed(&bus, card.n.id, 1).await?;
                }
            }
            Some(Request::Close(id, reason)) => {
                if store.remove(id).is_none() {
                    continue;
                }
                closed(&bus, id, reason).await?;
            }
            Some(Request::Invoke(id, key)) => {
                let Some(entry) = store.get(id) else { continue };
                let Some(action) = entry.card.action(&key) else {
                    if key == "default" {
                        store.remove(id);
                        closed(&bus, id, 2).await?;
                    }
                    out.unbounded_send(Message::Render(store.policy.clone(), store.visible()))?;
                    continue;
                };
                out.unbounded_send(Message::Activate(id, entry.card.serial, action))?;
                continue;
            }
            Some(Request::Activated(id, serial, key, token)) => {
                let Some(entry) = store.get(id).filter(|e| e.card.serial == serial) else {
                    continue;
                };
                let emitter = SignalEmitter::new(&bus, PATH)?;
                if let Some(token) = token {
                    Server::activation_token(&emitter, id, &token).await?;
                }
                Server::action_invoked(&emitter, id, &key).await?;
                if !entry.card.resident {
                    store.remove(id);
                    closed(&bus, id, 2).await?;
                }
            }
            None => {
                let now = Instant::now();
                let mut expired = vec![];
                store.entries.retain_mut(|entry| {
                    if entry.deadline.is_some_and(|t| t <= now) {
                        entry.deadline = None;
                        entry.shown = false;
                        if entry.card.transient {
                            expired.push(entry.card.n.id);
                            return false;
                        }
                    }
                    true
                });
                for id in expired {
                    closed(&bus, id, 1).await?;
                }
            }
        }
        out.unbounded_send(Message::Render(store.policy.clone(), store.visible()))?;
    }
}
pub fn events(socket: Option<UnixStream>) -> ui::UnboundedReceiver<Message> {
    let (out, rx) = ui::unbounded();
    std::thread::spawn(move || {
        if let Err(e) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run(out, socket))
        {
            eprintln!("notification service stopped: {e}");
            std::process::exit(1)
        }
    });
    rx
}
