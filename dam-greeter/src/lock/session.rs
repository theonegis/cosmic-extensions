// SPDX-License-Identifier: GPL-3.0-only
//! One login1 connection. Only a completed Wayland lock may release the sleep delay.
#[path = "console.rs"]
mod console;

use super::Msg;
use cosmic::iced::{
    futures::{FutureExt, SinkExt, Stream, StreamExt, channel::mpsc::Sender},
    stream,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use zbus::{
    Connection, Proxy,
    zvariant::{OwnedFd, OwnedObjectPath},
};
pub type Reports = UnboundedSender<bool>;
const NAME: &str = "org.freedesktop.login1";
async fn delay(manager: &Proxy<'_>, what: &str, why: &str) -> zbus::Result<OwnedFd> {
    manager
        .call("Inhibit", &(what, "DAM Locker", why, "delay"))
        .await
}

async fn sleep_delay(manager: &Proxy<'_>) -> zbus::Result<OwnedFd> {
    delay(manager, "sleep", "等待合成器确认锁定").await
}
// COSMIC puts shell helpers into user-manager scopes. Their PID may no
// longer have a login1 session, even though XDG_SESSION_ID is correct.
async fn current() -> zbus::Result<(Proxy<'static>, Proxy<'static>)> {
    let conn = Connection::system().await?;
    let mgr = Proxy::new(
        &conn,
        NAME,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let id = std::env::var("XDG_SESSION_ID")
        .map_err(|_| zbus::Error::Failure("missing session ID".into()))?;
    if id.is_empty() || id == "auto" || id == "self" {
        return Err(zbus::Error::Failure("missing explicit session".into()));
    }
    let path: OwnedObjectPath = mgr.call("GetSession", &(id.as_str(),)).await?;
    let session = Proxy::new(&conn, NAME, path, "org.freedesktop.login1.Session").await?;
    let (uid, _): (u32, OwnedObjectPath) = session.get_property("User").await?;
    if uid != unsafe { libc::getuid() }
        || session.get_property::<bool>("Remote").await?
        || session.get_property::<String>("Type").await? != "wayland"
        || session.get_property::<String>("Id").await? != id
    {
        return Err(zbus::Error::Failure("not the local Wayland session".into()));
    }
    Ok((mgr, session))
}
pub async fn check() -> zbus::Result<()> {
    let _ = current().await?;
    Ok(())
}
async fn listen(mut out: Sender<Msg>) -> zbus::Result<()> {
    let (mgr, session) = current().await?;
    let mut lock = session.receive_signal("Lock").await?;
    let mut sleep = mgr.receive_signal("PrepareForSleep").await?;
    let mut inhibitor = Some(sleep_delay(&mgr).await?);
    // Registration and VT discovery must not hold up the lock or sleep inhibitor.
    let mut handoff = std::pin::pin!(console::watch(&mgr, &session).fuse());
    let (tx, mut rx) = unbounded_channel();
    if out.send(Msg::Ready(tx)).await.is_err() {
        return Ok(());
    }
    if mgr.get_property::<bool>("PreparingForSleep").await? {
        let _ = out.send(Msg::Sleep(true)).await;
    } else if session.get_property::<bool>("LockedHint").await? {
        let _ = out.send(Msg::Lock).await;
    }
    loop {
        tokio::select! {
            event=lock.next()=>{
                if event.is_none(){break}
                let _=out.send(Msg::Lock).await;
            }
            event=sleep.next()=>{
                let Some(event)=event else{break};
                let suspend=event.body().deserialize::<bool>()?;
                let _=out.send(Msg::Sleep(suspend)).await;
            }
            _ = &mut handoff => {}
            value=rx.recv()=>{
                let Some(locked)=value else{break};
                if locked {inhibitor.take();}
                else if inhibitor.is_none(){inhibitor=Some(sleep_delay(&mgr).await?)}
                session.call::<_,_,()>("SetLockedHint",&(locked,)).await?;
            }
        }
    }
    Ok(())
}
pub fn events() -> impl Stream<Item = Msg> {
    stream::channel(8, |mut out: Sender<Msg>| async move {
        if let Err(e) = listen(out.clone()).await {
            eprintln!("login1: {e}")
        }
        let _ = out.send(Msg::Disconnected).await;
    })
}
