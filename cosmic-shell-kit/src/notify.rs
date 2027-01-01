// SPDX-License-Identifier: GPL-3.0-only
use crate::Msg;
use cosmic::{
    cosmic_config::{Config, ConfigGet},
    iced::futures::{StreamExt, channel::mpsc::UnboundedSender},
};
use std::{collections::HashMap, os::fd::FromRawFd, time::Instant};
use zbus::{Connection, Proxy, zvariant::OwnedValue};

pub const KEY: &str = "do_not_disturb";
pub fn config() -> Option<Config> {
    Config::new("com.system76.CosmicNotifications", 1).ok()
}
#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub time: Instant,
}
pub(crate) type Payload = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
    i32,
);
// Bound data retained for 100 notifications independently of visual wrapping.
pub(crate) fn bounded(mut text: String) -> String {
    if let Some((offset, _)) = text.char_indices().nth(8192) {
        text.truncate(offset);
        text.push('…');
    }
    text
}
impl Notice {
    pub(crate) fn from((app, id, _, summary, body, actions, _, _): Payload) -> Self {
        Self {
            id,
            app: app.chars().take(48).collect(),
            summary: bounded(summary),
            body: plain(&body),
            actions: actions
                .chunks_exact(2)
                .take(8)
                .map(|pair| (pair[0].clone(), pair[1].clone()))
                .collect(),
            time: Instant::now(),
        }
    }
    pub fn activate(&self) -> Msg {
        self.actions
            .iter()
            .find(|a| a.0 == "default")
            .or(self.actions.first())
            .map_or_else(
                || Msg::Dismiss(vec![self.id]),
                |a| Msg::Invoke(self.id, a.0.clone()),
            )
    }
}
fn plain(body: &str) -> String {
    let mut text = String::new();
    let lines = body
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n");
    let mut input = lines.as_str();
    while let Some((head, tail)) = input.split_once('<') {
        text.push_str(head);
        let Some((tag, rest)) = tail.split_once('>') else {
            text.push('<');
            input = tail;
            break;
        };
        if !matches!(tag, "b" | "/b" | "i" | "/i" | "u" | "/u" | "/a")
            && !tag.starts_with("a href=")
            && !tag.starts_with("img ")
        {
            text.push('<');
            text.push_str(tag);
            text.push('>');
        }
        input = rest;
    }
    text.push_str(input);
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .trim()
        .chars()
        .take(512)
        .collect()
}
pub fn record(list: &mut Vec<Notice>, n: Notice) {
    list.retain(|old| old.id != n.id);
    list.insert(0, n);
    list.truncate(100);
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
async fn worker(tx: UnboundedSender<Msg>) -> Result<()> {
    let fd = std::env::var("COSMIC_NOTIFICATIONS")?.parse::<i32>()?;
    if fd < 3 {
        return Err("invalid panel fd".into());
    }
    // The panel transfers ownership once to the dedicated applet at startup.
    let stream = unsafe { std::os::unix::net::UnixStream::from_raw_fd(fd) };
    listen(tx, stream).await
}
async fn listen(tx: UnboundedSender<Msg>, stream: std::os::unix::net::UnixStream) -> Result<()> {
    stream.set_nonblocking(true)?;
    let peer = zbus::connection::Builder::unix_stream(tokio::net::UnixStream::from_std(stream)?)
        .p2p()
        .build()
        .await?;
    let endpoint = "com.system76.NotificationsApplet";
    let path = "/com/system76/NotificationsApplet";
    let mut incoming = zbus::MessageStream::from(&peer);
    let bus = Connection::session().await?;
    let name = "org.freedesktop.Notifications";
    let session = Proxy::new(&bus, name, "/org/freedesktop/Notifications", name).await?;

    let mut closed = session.receive_signal("NotificationClosed").await?;
    let (send, mut rx) = tokio::sync::mpsc::channel(16);
    tx.unbounded_send(Msg::Ready(send))?;
    // A compatible Shell Kit daemon replays history after the receiver subscribes.
    let receiver = peer.clone();
    tokio::spawn(async move {
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            receiver.call_method(None::<&str>, path, Some(endpoint), "SyncHistory", &()),
        )
        .await;
    });
    let _watcher = config().and_then(|c| {
        let output = tx.clone();
        let _ = tx.unbounded_send(Msg::Muted(c.get(KEY).unwrap_or(false)));
        c.watch(move |c, _| {
            let _ = output.unbounded_send(Msg::Muted(c.get(KEY).unwrap_or(false)));
        })
        .ok()
    });
    loop {
        tokio::select! {
         msg = incoming.next() => {
              let Some(Ok(m)) = msg else {return Err("panel disconnected".into())};
              let header = m.header();
              if header.message_type()!=zbus::message::Type::Signal
                  || !header.interface().is_some_and(|i|i.as_str()==endpoint)
                  || !header.path().is_some_and(|p|p.as_str()==path){continue;}
              match header.member().map(|n|n.as_str()) {
                  Some("Forget")=>if let Ok((id,))=m.body().deserialize::<(u32,)>(){
                      tx.unbounded_send(Msg::Remove(id))?;
                  },
                  Some("Notify")=>if let Ok(data)=m.body().deserialize::<Payload>(){
                      tx.unbounded_send(Msg::New(Notice::from(data)))?;
                  },
                  _=>{}
              }
          },
         Some(m)=closed.next()=>if let Ok((id,_))=m.body().deserialize::<(u32,u32)>(){tx.unbounded_send(Msg::Remove(id))?},
         cmd=rx.recv()=>match cmd {
          Some(Command::Clear(ids))=>for id in ids {let _=session.call::<_,_,()>("CloseNotification",&(id,)).await;},
          Some(Command::Invoke(id,action))=>{let _=peer.call_method(None::<&str>,path,Some(endpoint),"InvokeAction",&(id,action)).await;},
          None=>return Ok(())
         }
        }
    }
}
#[derive(Debug, Clone)]
pub enum Command {
    Clear(Vec<u32>),
    Invoke(u32, String),
}
pub fn watch() -> impl cosmic::iced::futures::Stream<Item = Msg> {
    let (tx, rx) = cosmic::iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        if tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(worker(tx.clone()))
            .is_err()
        {
            let _ = tx.unbounded_send(Msg::Offline);
        }
    });
    rx
}
#[cfg(test)]
mod tests {
    use super::*;
    fn n(i: u32) -> Notice {
        Notice::from((
            "app".into(),
            i,
            "".into(),
            format!("通知 {i}"),
            "<b>中文</b> &amp; 2 &lt; 3".into(),
            vec![
                "other".into(),
                "view".into(),
                "default".into(),
                "open".into(),
            ],
            HashMap::new(),
            0,
        ))
    }
    #[test]
    fn update_without_duplicates() {
        let mut v = vec![];
        for i in 0..150 {
            record(&mut v, n(i))
        }
        record(&mut v, n(112));
        assert_eq!(v.len(), 100);
        assert_eq!(v[0].id, 112);
        assert_eq!(v[0].body, "中文 & 2 < 3");
        assert!(matches!(v[0].activate(),Msg::Invoke(112,a) if a=="default"));
    }

    #[tokio::test(flavor = "current_thread")]
    #[ignore = "requires a temporary HOME and dbus-run-session"]
    async fn panel_connection() {
        assert!(
            std::env::var("XDG_CONFIG_HOME")
                .unwrap()
                .starts_with("/tmp/dam-shell-test-")
        );
        let (out, mut events) = cosmic::iced::futures::channel::mpsc::unbounded();
        let (client, server) = std::os::unix::net::UnixStream::pair().unwrap();
        server.set_nonblocking(true).unwrap();
        let daemon = tokio::spawn(listen(out, client));
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            let peer = zbus::connection::Builder::unix_stream(
                tokio::net::UnixStream::from_std(server).unwrap(),
            )
            .server(zbus::Guid::generate())
            .unwrap()
            .p2p()
            .build()
            .await
            .unwrap();
            let Some(Msg::Ready(commands)) = events.next().await else {
                panic!("missing bridge")
            };
            let payload: Payload = (
                "example".into(),
                77,
                "".into(),
                "一条通知".into(),
                "中文正文".into(),
                vec!["default".into(), "打开".into()],
                HashMap::new(),
                0,
            );
            peer.emit_signal(
                None::<&str>,
                "/com/system76/NotificationsApplet",
                "com.system76.NotificationsApplet",
                "Notify",
                &payload,
            )
            .await
            .unwrap();
            while let Some(m) = events.next().await {
                if let Msg::New(n) = m {
                    assert_eq!(n.id, 77);
                    assert_eq!(n.body, "中文正文");
                    assert!(matches!(n.activate(), Msg::Invoke(77, _)));
                    drop(commands);
                    return;
                }
            }
            panic!("missing notification")
        })
        .await
        .unwrap();
        let _ = daemon.await.unwrap();
    }
}
