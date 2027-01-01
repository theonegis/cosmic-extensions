// SPDX-License-Identifier: GPL-3.0-only
use crate::{Msg, model::*};
use cosmic::{
    iced::futures::{StreamExt, channel::mpsc::UnboundedSender, future::join_all},
    widget::icon,
};
use std::{collections::HashMap, time::Duration};
use tokio::{sync::mpsc, time::timeout};
use zbus::{
    Connection, MessageStream,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

const WATCH: &str = "org.kde.StatusNotifierWatcher";
const ROOT: &str = "/StatusNotifierWatcher";
const SNI: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const WAIT: Duration = Duration::from_secs(2);
type Props = HashMap<String, OwnedValue>;
type Layout = (i32, Props, Vec<OwnedValue>);
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub sub: bool,
    pub checked: Option<bool>,
    pub divider: bool,
}
#[derive(Debug, Clone)]
pub enum Action {
    Primary,
    Middle,
    Scroll(i32, &'static str),
    Menu(i32, bool),
    Click(i32),
}
pub type Command = (String, Option<String>, Action);

fn split(addr: &str) -> (&str, &str) {
    addr.find('/')
        .map_or((addr, "/StatusNotifierItem"), |n| addr.split_at(n))
}
fn string(map: &Props, key: &str) -> String {
    map.get(key)
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or_default()
        .to_owned()
}
fn flag(map: &Props, key: &str, default: bool) -> bool {
    map.get(key)
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(default)
}
fn parse_menu(children: Vec<OwnedValue>) -> Vec<Entry> {
    children
        .into_iter()
        .filter_map(|v| {
            let (id, p, kids): Layout = v.try_into().ok()?;
            if !flag(&p, "visible", true) {
                return None;
            }
            let label = string(&p, "label")
                .replace("__", "\0")
                .replace('_', "")
                .replace('\0', "_");
            let divider = string(&p, "type") == "separator";
            if !divider && label.is_empty() {
                return None;
            }
            Some(Entry {
                id,
                label,
                divider,
                enabled: flag(&p, "enabled", true),
                sub: !kids.is_empty() || string(&p, "children-display") == "submenu",
                checked: p
                    .get("toggle-state")
                    .and_then(|v| i32::try_from(v).ok())
                    .filter(|v| *v >= 0)
                    .map(|v| v == 1),
            })
        })
        .collect()
}

// Electron can give unrelated applications the same chrome_status_icon_N id.
// Use only the bus owner's process name, never command lines or window titles.
async fn owner_name(c: &Connection, dest: &str) -> Option<String> {
    let pid = c
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetConnectionUnixProcessID",
            &(dest,),
        )
        .await
        .ok()?
        .body()
        .deserialize::<u32>()
        .ok()?;
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let name = name.trim();
    (!name.is_empty() && name != "electron").then(|| name.to_owned())
}
fn input_icon(engine: &str, mode: &str) -> Option<(icon::Handle, &'static str)> {
    let (bytes, source): (&'static [u8], _) = match (engine, mode) {
        ("keyboard-us", _) => (include_bytes!("../icons/us.svg"), "keyboard-us"),
        ("wowtype", "zh") => (include_bytes!("../icons/zh.svg"), "wowtype-zh"),
        ("wowtype", "en") => (include_bytes!("../icons/en.svg"), "wowtype-en"),
        _ => return None,
    };
    let mut handle = icon::from_svg_bytes(bytes);
    handle.symbolic = true;
    Some((handle, source))
}

// Reuse tray notifications. Do not activate an input service just for its icon.
async fn fcitx_icon(c: &Connection) -> Option<(icon::Handle, &'static str)> {
    let query = |service, path, iface, method| async move {
        let reply = c
            .call_method(Some(service), path, Some(iface), method, &())
            .await
            .ok()?;
        reply.body().deserialize::<String>().ok()
    };
    let engine = query(
        "org.fcitx.Fcitx5",
        "/controller",
        "org.fcitx.Fcitx.Controller1",
        "CurrentInputMethod",
    )
    .await?;
    let mode = if engine == "wowtype" {
        query(
            "org.wowtype.Input",
            "/org/wowtype/Input",
            "org.wowtype.Input1",
            "Mode",
        )
        .await?
    } else {
        String::new()
    };
    input_icon(&engine, &mode)
}

async fn item(c: &Connection, addr: &str) -> Result<Item> {
    let (dest, path) = split(addr);
    let mut p: Props = c
        .call_method(Some(dest), path, Some(PROPS), "GetAll", &(SNI,))
        .await?
        .body()
        .deserialize()?;
    let mut id = string(&p, "Id");
    let mut title = string(&p, "Title");
    let tip = p
        .remove("ToolTip")
        .and_then(|v| <(String, Pixmaps, String, String)>::try_from(v).ok())
        .map(|t| t.2)
        .unwrap_or_default();
    if id.is_empty() {
        id = dest.to_owned()
    }
    if id.starts_with("chrome_status_icon_")
        && let Some(name) = owner_name(c, dest).await
    {
        if title.is_empty() {
            title = name.clone();
        }
        if !name.eq_ignore_ascii_case("chrome") {
            id = name;
        }
    }
    if title.is_empty() {
        title = if tip.is_empty() {
            id.clone()
        } else {
            tip.clone()
        }
    }
    let status = string(&p, "Status");
    let attention = status == "NeedsAttention";
    let name = string(&p, "IconName");
    let live = input_method(&id) || input_method(&name);
    let path = launcher(&id, &title, &tip, &name);
    let input = if id.eq_ignore_ascii_case("fcitx") || id.eq_ignore_ascii_case("fcitx5") {
        timeout(Duration::from_millis(300), fcitx_icon(c))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let (image, source) = if let Some(icon) = input {
        icon
    } else if let Some(pic) = path {
        (icon::from_path(pic), "launcher")
    } else {
        let pix = |key: &str| {
            p.get(key)
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| Pixmaps::try_from(v).ok())
                .and_then(rgba)
        };
        let bitmap = if attention && !live {
            pix("AttentionIconPixmap")
        } else {
            None
        }
        .or_else(|| pix("IconPixmap"));
        if let Some((w, h, data)) = bitmap {
            (icon::from_raster_pixels(w, h, data), "pixmap")
        } else if !name.is_empty() && !name.contains('/') {
            (icon::from_name(name).handle(), "theme")
        } else {
            (
                icon::from_name("application-x-executable-symbolic").handle(),
                "fallback",
            )
        }
    };
    let menu = p
        .remove("Menu")
        .and_then(|v| OwnedObjectPath::try_from(v).ok())
        .map(|s| s.to_string())
        .filter(|s| s != "/" && s != "/NO_DBUSMENU");
    Ok(Item {
        address: addr.to_string(),
        key: Key { id, dup: 0 },
        title,
        menu,
        menu_only: flag(&p, "ItemIsMenu", false),
        passive: status == "Passive",
        image,
        source,
    })
}
async fn list(c: &Connection) -> Result<Vec<String>> {
    let (value,): (OwnedValue,) = c
        .call_method(
            Some(WATCH),
            ROOT,
            Some(PROPS),
            "Get",
            &(WATCH, "RegisteredStatusNotifierItems"),
        )
        .await?
        .body()
        .deserialize()?;
    Ok(value.try_into()?)
}
async fn menu(
    c: &Connection,
    addr: &str,
    path: &str,
    parent: i32,
    show: bool,
) -> Result<Vec<Entry>> {
    let dest = Some(split(addr).0);
    if show {
        let _ = c
            .call_method(dest, path, Some(MENU), "AboutToShow", &(parent,))
            .await;
    }
    let props = [
        "label",
        "enabled",
        "visible",
        "type",
        "toggle-state",
        "children-display",
    ];
    let (_, (_, _, nodes)): (u32, Layout) = c
        .call_method(
            dest,
            path,
            Some(MENU),
            "GetLayout",
            &(parent, 1i32, props.as_slice()),
        )
        .await?
        .body()
        .deserialize()?;
    Ok(parse_menu(nodes))
}
async fn dispatch(
    c: &Connection,
    (address, path, action): Command,
    tx: &UnboundedSender<Msg>,
) -> Result<()> {
    let (dest, obj) = split(&address);
    match action {
        Action::Menu(parent, show) => {
            if let Some(path) = path {
                let rows = menu(c, &address, &path, parent, show).await?;
                let _ = tx.unbounded_send(Msg::Layout(address, parent, rows));
            } else {
                c.call_method(Some(dest), obj, Some(SNI), "ContextMenu", &(0i32, 0i32))
                    .await?;
            }
        }
        Action::Click(id) => {
            let path = path.ok_or("missing menu")?;
            c.call_method(
                Some(dest),
                path.as_str(),
                Some(MENU),
                "Event",
                &(id, "clicked", Value::from(0i32), 0u32),
            )
            .await?;
        }
        Action::Scroll(delta, axis) => {
            c.call_method(Some(dest), obj, Some(SNI), "Scroll", &(delta, axis))
                .await?;
        }
        Action::Primary | Action::Middle => {
            let name = if matches!(action, Action::Primary) {
                "Activate"
            } else {
                "SecondaryActivate"
            };
            c.call_method(Some(dest), obj, Some(SNI), name, &(0i32, 0i32))
                .await?;
        }
    }
    Ok(())
}

pub async fn probe() -> Result<()> {
    let c = Connection::session().await?;
    let addresses = list(&c).await?;
    for addr in addresses {
        let it = timeout(WAIT, item(&c, &addr)).await??;
        let count = if let Some(path) = &it.menu {
            timeout(WAIT, menu(&c, &addr, path, 0, false)).await??.len()
        } else {
            0
        };
        println!("{} {} menu={count}", it.key.id, it.source);
    }
    Ok(())
}

// Keep D-Bus on a single worker. COSMIC owns the watcher, including on login.
async fn register(c: &Connection, host: &str) -> Result<()> {
    if list(c).await.is_err() {
        let _ = c
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "StartServiceByName",
                &("com.system76.CosmicStatusNotifierWatcher", 0u32),
            )
            .await;
    }
    c.call_method(
        Some(WATCH),
        ROOT,
        Some(WATCH),
        "RegisterStatusNotifierHost",
        &(host,),
    )
    .await?;
    Ok(())
}
async fn worker(tx: UnboundedSender<Msg>) -> Result<()> {
    let c = Connection::session().await?;
    let host = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    c.request_name(host.as_str()).await?;
    let mut streams = Vec::new();
    for rule in [
        "type='signal',interface='org.kde.StatusNotifierWatcher'",
        "type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.kde.StatusNotifierWatcher'",
        "type='signal',interface='org.kde.StatusNotifierItem'",
        "type='signal',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',arg0='org.kde.StatusNotifierItem'",
        "type='signal',interface='com.canonical.dbusmenu'",
    ] {
        streams.push(MessageStream::for_match_rule(rule, &c, Some(64)).await?);
    }
    let mut signals = cosmic::iced::futures::stream::select_all(streams);
    let (sender, mut commands) = mpsc::channel::<Command>(64);
    tx.unbounded_send(Msg::Ready(sender))?;
    timeout(WAIT, register(&c, &host)).await??;
    let mut active: Vec<Item> = vec![];
    let mut owners = HashMap::new();
    let mut changed = Some(String::new());
    let mut retry = false;
    loop {
        if let Some(who) = changed.take() {
            let addresses = if who.is_empty() {
                timeout(WAIT, list(&c)).await??
            } else {
                active.iter().map(|i| i.address.clone()).collect()
            };
            active.retain(|i| addresses.contains(&i.address));
            owners.retain(|addr, _| addresses.contains(addr));
            let events = addresses
                .iter()
                .filter(|a| who.is_empty() || owners.get(*a) == Some(&who))
                .map(|addr| {
                    let conn = &c;
                    async move {
                        let dest = split(addr).0;
                        let owner = if dest.starts_with(':') {
                            Some(dest.to_owned())
                        } else {
                            conn.call_method(
                                Some("org.freedesktop.DBus"),
                                "/org/freedesktop/DBus",
                                Some("org.freedesktop.DBus"),
                                "GetNameOwner",
                                &(dest,),
                            )
                            .await
                            .ok()
                            .and_then(|r| r.body().deserialize::<String>().ok())
                        };
                        (addr, owner, timeout(WAIT, item(conn, addr)).await)
                    }
                });
            for (addr, owner, result) in join_all(events).await {
                if let Some(o) = owner {
                    owners.insert(addr.clone(), o);
                }
                if let Ok(Ok(mut next)) = result {
                    if let Some(old) = active.iter_mut().find(|i| i.address == *addr) {
                        next.key.dup = old.key.dup;
                        *old = next;
                    } else {
                        while active.iter().any(|i| i.key == next.key) {
                            next.key.dup += 1
                        }
                        active.push(next)
                    }
                }
            }
            retry = addresses.len() != active.len();
            tx.unbounded_send(Msg::Items(active.clone()))?;
        }
        tokio::select! {
            _=tokio::time::sleep(Duration::from_secs(5)),if retry=>changed=Some(String::new()),
            req=commands.recv()=>{
                let Some(req)=req else{return Ok(())};
                let c=c.clone();let tx=tx.clone();
                tokio::spawn(async move{
                    let address=req.0.clone();
                    if !matches!(timeout(WAIT,dispatch(&c,req,&tx)).await,Ok(Ok(()))){
                        let _=tx.unbounded_send(Msg::Failed(address));
                    }
                });
            }
            signal=signals.next()=>{
                let msg=signal.ok_or("bus disconnected")??;
                let h=msg.header();
                match h.interface().map(|i|i.as_str()).unwrap_or_default(){
                    WATCH=>changed=Some(String::new()),
                    "org.freedesktop.DBus"=>{timeout(WAIT,register(&c,&host)).await??;changed=Some(String::new());}
                    MENU=>{
                        if matches!(h.member().map(|m|m.as_str()),Some("LayoutUpdated"|"ItemsPropertiesUpdated")){
                            for it in &active{
                                if owners.get(&it.address).map(String::as_str)==h.sender().map(|s|s.as_str()) && it.menu.as_deref()==h.path().map(|p|p.as_str()){
                                    tx.unbounded_send(Msg::MenuChanged(it.address.clone()))?;
                                }
                            }
                        }
                    }
                    _=>if let Some(sender)=h.sender().map(|n|n.to_string()){
                        if owners.values().any(|s|s==&sender){changed=Some(sender)}
                    }
                }
            }
        }
    }
}
pub fn watch() -> impl cosmic::iced::futures::Stream<Item = Msg> {
    let (tx, rx) = cosmic::iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        runtime().block_on(async {
            while !tx.is_closed() {
                if let Err(e) = worker(tx.clone()).await {
                    eprintln!("Status Hub: {e}");
                }
                let _ = tx.unbounded_send(Msg::Offline);
                tokio::time::sleep(Duration::from_secs(4)).await;
            }
        })
    });
    rx
}
pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_input_modes() {
        for (engine, mode, expected) in [
            ("wowtype", "zh", "wowtype-zh"),
            ("wowtype", "en", "wowtype-en"),
            ("keyboard-us", "zh", "keyboard-us"),
        ] {
            let (image, source) = input_icon(engine, mode).unwrap();
            assert!(image.symbolic);
            assert_eq!(source, expected);
        }
        assert!(input_icon("wowtype", "unknown").is_none());
        assert!(input_icon("pinyin", "zh").is_none());
    }
    #[test]
    fn watcher_addresses() {
        assert_eq!(split(":1.22"), (":1.22", "/StatusNotifierItem"));
        assert_eq!(
            split("org.example.Tray/Items/2"),
            ("org.example.Tray", "/Items/2")
        );
    }
}
