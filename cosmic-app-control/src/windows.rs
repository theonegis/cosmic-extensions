use cosmic::cctk::wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry,
};
use cosmic::cctk::wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1 as handle, ext_foreign_toplevel_list_v1 as list,
};
use std::{
    collections::BTreeMap,
    env,
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
};
#[derive(Default)]
struct Windows {
    pending: BTreeMap<u32, String>,
    current: BTreeMap<u32, String>,
    dirty: bool,
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Windows {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<list::ExtForeignToplevelListV1, ()> for Windows {
    fn event(
        _: &mut Self,
        _: &list::ExtForeignToplevelListV1,
        _: list::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
    cosmic::cctk::wayland_client::event_created_child!(Windows,list::ExtForeignToplevelListV1,[list::EVT_TOPLEVEL_OPCODE => (handle::ExtForeignToplevelHandleV1,())]);
}
impl Dispatch<handle::ExtForeignToplevelHandleV1, ()> for Windows {
    fn event(
        s: &mut Self,
        h: &handle::ExtForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let k = h.id().protocol_id();
        match event {
            handle::Event::AppId { app_id } => {
                s.pending.insert(k, app_id);
                return;
            }
            handle::Event::Done => {
                let id = s
                    .pending
                    .remove(&k)
                    .or_else(|| (!s.current.contains_key(&k)).then(String::new));
                let Some(id) = id else { return };
                if s.current.get(&k) == Some(&id) {
                    return;
                }
                s.current.insert(k, id);
            }
            handle::Event::Closed => {
                s.pending.remove(&k);
                s.current.remove(&k);
                h.destroy();
            }
            _ => return,
        }
        s.dirty = true;
    }
}
pub fn listen(
    notify: Option<&dyn Fn(Vec<String>)>,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let conn = if let Ok(raw) = env::var("X_PRIVILEGED_WAYLAND_SOCKET") {
        let fd = raw.parse::<i32>()?;
        if fd < 3 {
            return Err("invalid host socket".into());
        }
        // COSMIC transfers a separate host connection, owned once by this listener.
        Connection::from_socket(UnixStream::from(unsafe { OwnedFd::from_raw_fd(fd) }))?
    } else {
        Connection::connect_to_env()?
    };
    let (globals, mut q) = registry_queue_init::<Windows>(&conn)?;
    let _list: list::ExtForeignToplevelListV1 = globals.bind(&q.handle(), 1..=1, ())?;
    let mut s = Windows::default();
    for _ in 0..2 {
        q.roundtrip(&mut s)?;
    }
    let ids: Vec<_> = s.current.values().cloned().collect();
    if let Some(notify) = notify {
        notify(ids);
        loop {
            s.dirty = false;
            q.blocking_dispatch(&mut s)?;
            if s.dirty {
                notify(s.current.values().cloned().collect());
            }
        }
    }
    Ok(ids)
}
