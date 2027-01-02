// SPDX-License-Identifier: GPL-3.0-only
//! One private relay per Wayland connection. The app and the extension allocate
//! IDs independently; only protocol-declared object references are translated.
#[path = "controls.rs"]
mod controls;
#[path = "warp.rs"]
pub mod warp;
use crate::{
    rules::{Rules, key},
    startup::{Hint, Startup},
    wire::*,
};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Arg {
    Word,
    Bytes,
    Fd,
    Obj,
    New(&'static str),
}
#[derive(Clone, Copy)]
struct Interface {
    name: &'static str,
    version: u32,
    requests: &'static [&'static [Arg]],
    events: &'static [&'static [Arg]],
}
include!(concat!(env!("OUT_DIR"), "/interfaces.rs"));
const ALPHA: &str = "wp_alpha_modifier_v1";
const BLUR: &str = "ext_background_effect_manager_v1";
const SERVER: u32 = 0xff000000;
const REG: u32 = 2;
const DECORATION: &str = "zxdg_toplevel_decoration_v1";
const CLIENT_SIDE: u32 = 1;

#[derive(Default)]
struct Decoration {
    id: u32,
    preferred: Option<u32>,
    splash: bool,
}
impl Decoration {
    fn update(&mut self, splash: bool, up: &mut Buffer) {
        if self.splash == splash {
            return;
        }
        self.splash = splash;
        // Respect an existing client-side preference. Otherwise restore the
        // latest explicit request or the compositor default on transition.
        if self.preferred == Some(CLIENT_SIDE) {
            return;
        }
        if splash {
            up.send(self.id, 1, &[CLIENT_SIDE]);
        } else if let Some(mode) = self.preferred {
            up.send(self.id, 1, &[mode]);
        } else {
            up.send(self.id, 2, &[]);
        }
    }
}

#[derive(Default)]
struct Popup {
    grabbed: bool,
    geometry: Option<[u32; 4]>,
    changed: bool,
}

#[derive(Default)]
struct Effect {
    popup: Option<Popup>,
    app: String,
    startup: Startup,
    decoration: Option<Decoration>,
    dialog: Option<u32>,
    corners: warp::Corners,
    alpha: Option<u32>,
    blur: Option<u32>,
    applied: Option<u32>,
    owns_alpha: bool,
    owns_blur: bool,
}
impl Effect {
    fn splash_decoration(&self) -> bool {
        !self.startup.parent && self.dialog.is_none() && self.startup.splash()
    }

    fn reset(&mut self, up: &mut Buffer) {
        for id in [self.alpha.take(), self.blur.take()].into_iter().flatten() {
            up.send(id, 0, &[])
        }
        self.applied = None;
    }
}
#[derive(Default)]
struct Objects {
    next: u32,
    free: Vec<u32>,
    ids: HashMap<u32, u32>,
    objects: HashMap<u32, (Option<u32>, Interface)>,
}
impl Objects {
    fn new_id(&mut self, client: Option<u32>, name: &str) -> Result<u32> {
        let iface = interface(name).context("unadvertised interface")?;
        let id = if let Some(id) = self.free.pop() {
            id
        } else {
            self.next += 1;
            self.next
        };
        ensure!(id < SERVER, "object id space exhausted");
        if let Some(c) = client {
            ensure!(
                c != 0 && c < SERVER && self.ids.insert(c, id).is_none(),
                "duplicate client object"
            )
        }
        self.objects.insert(id, (client, iface));
        Ok(id)
    }
    fn id(&self, id: u32, event: bool) -> Result<u32> {
        if id == 0 || id >= SERVER {
            return Ok(id);
        }
        if event {
            self.objects.get(&id).and_then(|o| o.0)
        } else {
            self.ids.get(&id).copied()
        }
        .with_context(|| format!("unknown object {id} (event={event})"))
    }
}
pub struct Relay {
    pub buttons: controls::Controls,
    objects: Objects,
    roles: HashMap<u32, u32>,
    windows: HashMap<u32, Effect>,
    compositor: u32,
    subcompositor: u32,
    shm: u32,
    pixel: u32,
    pub warp: bool,
    alpha: u32,
    blur: u32,
    capable: bool,
    rules: Rules,
    trace: bool,
    pub up: Buffer,
    pub down: Buffer,
}

impl Relay {
    pub fn new(rules: Rules, trace: bool) -> Result<Self> {
        let mut objects = Objects::default();
        objects.new_id(Some(1), "wl_display")?;
        objects.new_id(None, "wl_registry")?;
        let mut up = Buffer::default();
        up.send(1, 1, &[REG]);
        Ok(Self {
            buttons: Default::default(),
            objects,
            rules,
            trace,
            roles: HashMap::new(),
            windows: HashMap::new(),
            compositor: 0,
            subcompositor: 0,
            shm: 0,
            pixel: 0,
            warp: false,
            alpha: 0,
            blur: 0,
            capable: false,
            up,
            down: Buffer::default(),
        })
    }
    fn global(&mut self, b: &[u8]) -> Result<()> {
        let name = string(b, 12)?;
        let target = match name {
            ALPHA => &mut self.alpha,
            BLUR => &mut self.blur,
            "wl_subcompositor" if self.warp || self.buttons.enabled() => &mut self.subcompositor,
            "wl_shm" if self.warp || self.buttons.enabled() => &mut self.shm,
            "wl_compositor" => &mut self.compositor,
            _ => return Ok(()),
        };
        if *target == 0 {
            *target = self.objects.new_id(None, name)?;
            let mut bind = b.to_vec();
            set(&mut bind, 0, REG);
            let last = bind.len() - 4;
            set(&mut bind, last, 1);
            bind.extend(target.to_ne_bytes());
            let n = bind.len();
            set(&mut bind, 4, (n as u32) << 16);
            self.up.bytes.extend(bind);
        }
        Ok(())
    }
    fn apply(&mut self, surface: u32) -> Result<()> {
        let Some(w) = self.windows.get_mut(&surface) else {
            return Ok(());
        };
        let splash = w.splash_decoration();
        if let Some(dec) = &mut w.decoration {
            dec.update(splash, &mut self.up);
        }
        // Interactive menus can blur behind their content. Never fade their
        // text or guess the size of transparent client-side shadow margins.
        let mut area = [0, 0, 1 << 20, 1 << 20];
        let mut changed = false;
        let opacity = if let Some(popup) = &mut w.popup {
            if popup.grabbed
                && w.startup.attached
                && !w.owns_blur
                && let Some(rect) = popup.geometry
                && self.rules.contains_key(&w.app)
            {
                area = rect;
                changed = popup.changed;
                Some(100)
            } else {
                None
            }
        } else if w.startup.ready() {
            self.rules.get(&w.app).copied()
        } else {
            None
        };
        if opacity == w.applied && !changed {
            return Ok(());
        }
        if opacity.is_some() && (self.compositor == 0 || self.alpha == 0 || !self.capable) {
            return Ok(());
        }
        // Include the whole window when an app normally damages only a small region.
        self.up.send(surface, 2, &[0, 0, 1 << 20, 1 << 20]);
        let Some(percent) = opacity else {
            w.reset(&mut self.up);
            if self.trace {
                eprintln!("native-blur: reset {}", w.app)
            }
            return Ok(());
        };

        if w.popup.is_none() && !w.owns_alpha {
            let id = if let Some(id) = w.alpha {
                id
            } else {
                let id = self.objects.new_id(None, "wp_alpha_modifier_surface_v1")?;
                self.up.send(self.alpha, 1, &[id, surface]);
                w.alpha = Some(id);
                id
            };
            self.up
                .send(id, 1, &[((u32::MAX as u64 * percent as u64) / 100) as u32]);
        }
        if !w.owns_blur && (w.blur.is_none() || changed) {
            let id = if let Some(id) = w.blur {
                id
            } else {
                let id = self
                    .objects
                    .new_id(None, "ext_background_effect_surface_v1")?;
                self.up.send(self.blur, 1, &[id, surface]);
                w.blur = Some(id);
                id
            };
            let region = self.objects.new_id(None, "wl_region")?;
            self.up.send(self.compositor, 1, &[region]);
            self.up.send(region, 1, &area);
            self.up.send(id, 1, &[region]);
            self.up.send(region, 0, &[]);
            if let Some(popup) = &mut w.popup {
                popup.changed = false;
            }
        }
        w.applied = opacity;
        if self.trace {
            eprintln!(
                "native-blur: {} {}% alpha={} blur={}",
                w.app,
                percent,
                w.alpha.is_some(),
                w.blur.is_some()
            )
        }
        Ok(())
    }
    pub fn update(&mut self, rules: Rules) {
        self.rules = rules
    }
    fn request(&mut self, id: u32, iface: &str, op: u16, b: &[u8]) -> Result<()> {
        match (iface, op) {
            ("xdg_wm_base", 2) => {
                self.roles.insert(get(b, 8)?, get(b, 12)?);
            }
            ("xdg_surface", 4) if self.warp => {
                if let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s)) {
                    w.corners.ack(get(b, 8)?);
                }
            }
            ("xdg_surface", 1) => {
                if let Some(&s) = self.roles.get(&id) {
                    self.roles.insert(get(b, 8)?, s);
                    self.windows.entry(s).or_default();
                }
            }
            ("xdg_surface", 2) => {
                // get_popup refers to the parent's xdg_surface, not its toplevel.
                let parent = get(b, 12)?;
                if let Some(&s) = self.roles.get(&id)
                    && let Some(w) = self.roles.get(&parent).and_then(|p| self.windows.get(p))
                    && w.popup
                        .as_ref()
                        .map_or_else(|| w.startup.primary(), |p| p.grabbed)
                {
                    let app = w.app.clone();
                    self.roles.insert(get(b, 8)?, s);
                    let child = self.windows.entry(s).or_default();
                    child.startup.parent = true;
                    child.app = app;
                    child.popup = Some(Popup::default());
                }
            }
            ("xdg_popup", 1) | ("xdg_surface", 3) => {
                if let Some(popup) = self
                    .roles
                    .get(&id)
                    .and_then(|s| self.windows.get_mut(s))
                    .and_then(|w| w.popup.as_mut())
                {
                    if iface == "xdg_popup" {
                        popup.grabbed = true;
                    } else {
                        let rect = [get(b, 8)?, get(b, 12)?, get(b, 16)?, get(b, 20)?];
                        if popup.geometry != Some(rect) {
                            popup.geometry = Some(rect);
                            popup.changed = true;
                        }
                    }
                }
            }
            ("zxdg_decoration_manager_v1" | "xdg_wm_dialog_v1", 1) => {
                let object = get(b, 8)?;
                if let Some(&surface) = self.roles.get(&get(b, 12)?)
                    && let Some(w) = self.windows.get_mut(&surface)
                {
                    self.roles.insert(object, surface);
                    if iface == "xdg_wm_dialog_v1" {
                        w.dialog = Some(object);
                    } else {
                        w.decoration = Some(Decoration {
                            id: object,
                            ..Default::default()
                        });
                    }
                }
            }
            (DECORATION | "xdg_dialog_v1", 0) => {
                if let Some(s) = self.roles.remove(&id)
                    && let Some(w) = self.windows.get_mut(&s)
                {
                    if iface == DECORATION {
                        w.decoration = None;
                    } else if w.dialog == Some(id) {
                        w.dialog = None;
                        w.startup.modal = false;
                    }
                }
            }
            ("xdg_dialog_v1", 1 | 2) => {
                if let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s))
                    && w.dialog == Some(id)
                {
                    w.startup.modal = op == 1;
                }
            }
            ("xdg_toplevel", 1 | 2 | 3 | 7 | 8) => {
                if let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s)) {
                    match op {
                        1 => w.startup.parent = get(b, 8)? != 0,
                        2 => w.startup.title(string(b, 8)?),
                        3 => {
                            w.app = key(string(b, 8)?);
                            w.startup.app_id = Hint::marker(&w.app);
                            if self.trace {
                                eprintln!(
                                    "native-blur: toplevel {:?} matched={}",
                                    w.app,
                                    self.rules.contains_key(&w.app)
                                )
                            }
                        }
                        7 => w.startup.max = (get(b, 8)?, get(b, 12)?),
                        8 => w.startup.min = (get(b, 8)?, get(b, 12)?),
                        _ => unreachable!(),
                    }
                }
            }
            ("xdg_toplevel_tag_manager_v1", 1) => {
                if let Some(w) = self
                    .roles
                    .get(&get(b, 8)?)
                    .and_then(|s| self.windows.get_mut(s))
                {
                    w.startup.tag = Hint::marker(string(b, 12)?);
                }
            }
            ("wl_surface", 1) => {
                if let Some(w) = self.windows.get_mut(&id) {
                    w.startup.attached = get(b, 8)? != 0;
                    if !w.startup.attached {
                        w.startup.main = false;
                    }
                }
            }
            ("xdg_toplevel" | "xdg_surface" | "xdg_popup", 0) => {
                if let Some(s) = self.roles.remove(&id)
                    && let Some(mut w) = self.windows.remove(&s)
                {
                    w.corners.hide(&mut self.up);
                    w.reset(&mut self.up)
                }
            }
            ("wl_surface", 0) => {
                if let Some(mut w) = self.windows.remove(&id) {
                    w.corners.hide(&mut self.up);
                    w.reset(&mut self.up)
                }
            }
            ("wl_surface", 6) => {
                if self.warp {
                    self.corners(id)?;
                }
                self.apply(id)?;
            }
            // Never create two effect objects on an app-managed surface.
            (ALPHA | BLUR, 1) => {
                let w = self.windows.entry(get(b, 12)?).or_default();
                if iface == ALPHA {
                    w.owns_alpha = true
                } else {
                    w.owns_blur = true
                }
                w.reset(&mut self.up);
            }
            _ => (),
        }
        Ok(())
    }
    fn frame(&mut self, b: &mut [u8], event: bool) -> Result<(bool, usize)> {
        let sender = get(b, 0)?;
        let op = get(b, 4)? as u16;
        if self.trace && event && sender == 1 && op == 0 {
            eprintln!("protocol error id={} code={}", get(b, 8)?, get(b, 12)?);
        }
        let id = if event {
            sender
        } else {
            self.objects.id(sender, false)?
        };
        let (client, iface) = *self.objects.objects.get(&id).context("unknown sender")?;
        if event && self.buttons.tracking && self.button_event(id, iface.name, op, b)? {
            return Ok((false, 0));
        }
        if event && id == REG {
            if op == 0 {
                self.global(b)?
            }
            return Ok((false, 0));
        }
        if event && id == self.blur && op == 0 {
            self.capable = get(b, 8)? & 1 != 0;
            return Ok((false, 0));
        }
        if event && client.is_none() && matches!(iface.name, "wl_shm" | "wl_surface" | "wl_buffer")
        {
            return Ok((false, 0));
        }
        if event
            && self.warp
            && op == 0
            && let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s))
        {
            match iface.name {
                "xdg_toplevel" => w.corners.configure(b)?,
                "xdg_surface" => w.corners.serial(get(b, 8)?),
                _ => (),
            }
        }
        if event && id == 1 && op == 1 {
            // wl_display.delete_id carries an integer, not an object argument.
            let dead = get(b, 8)?;
            let (old, _) = self
                .objects
                .objects
                .remove(&dead)
                .context("invalid delete_id")?;
            self.objects.free.push(dead);
            if let Some(c) = old {
                self.objects.ids.remove(&c);
                set(b, 8, c);
                return Ok((true, 0));
            }
            return Ok((false, 0));
        }
        set(
            b,
            0,
            if event {
                client.context("private sender")?
            } else {
                id
            },
        );
        if iface.name == "wl_registry" && op == 0 {
            let name = string(b, 12)?;
            let Some(advertised) = interface(name) else {
                ensure!(event, "invalid interface binding");
                return Ok((false, 0));
            };
            if event {
                let end = b.len() - 4;
                let version = get(b, end)?.min(advertised.version);
                set(b, end, version);
            } else {
                let end = b.len() - 4;
                let new = self.objects.new_id(Some(get(b, end)?), name)?;
                set(b, end, new)
            }
            return Ok((true, 0));
        }
        let args = if event { iface.events } else { iface.requests };
        let mut pos = 8;
        let mut fds = 0;
        for arg in *args
            .get(op as usize)
            .with_context(|| format!("unknown {} opcode {op}", iface.name))?
        {
            if matches!(arg, Arg::Fd) {
                fds += 1;
                continue;
            }
            let n = get(b, pos)?;
            match arg {
                // Late leave events, touch or drag events can still reference
                // the transparent tile until the compositor retires its ID.
                Arg::Obj
                    if event
                        && matches!(self.objects.objects.get(&n),Some((None,iface)) if iface.name=="wl_surface") =>
                {
                    return Ok((false, 0));
                }
                Arg::Obj => set(
                    b,
                    pos,
                    self.objects
                        .id(n, event)
                        .with_context(|| format!("{} op {op}", iface.name))?,
                ),
                Arg::New(name) if event => {
                    ensure!(n >= SERVER, "invalid server object");
                    self.objects
                        .objects
                        .insert(n, (Some(n), interface(name).context("unknown event type")?));
                }
                Arg::New(name) => set(b, pos, self.objects.new_id(Some(n), name)?),
                Arg::Bytes => pos += (n as usize).next_multiple_of(4),
                _ => (),
            }
            pos += 4;
        }
        ensure!(pos == b.len(), "bad {} frame size", iface.name);
        if !event {
            // set_mode / unset_mode have no FDs. While the splash owns the
            // preference, defer these requests without creating configure loops.
            if iface.name == DECORATION
                && matches!(op, 1 | 2)
                && let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s))
                && let splash = w.splash_decoration()
                && let Some(dec) = &mut w.decoration
            {
                dec.preferred = if op == 1 { Some(get(b, 8)?) } else { None };
                if dec.splash {
                    // A client can wait for configure before committing its
                    // main window. Forward a fresh preference immediately.
                    dec.splash = splash;
                    if splash {
                        return Ok((false, 0));
                    }
                }
            }
            self.request(id, iface.name, op, b)?;
            if self.buttons.tracking {
                self.button_request(id, iface.name, op, b)?;
            }
            if id >= SERVER
                && matches!(
                    (iface.name, op),
                    ("wl_data_offer", 2)
                        | ("zwp_primary_selection_offer_v1", 1)
                        | ("ext_data_control_offer_v1", 1)
                )
            {
                self.objects.objects.remove(&id);
            }
        }
        Ok((true, fds))
    }
    pub fn process(&mut self, input: &mut Buffer, event: bool) -> Result<()> {
        let mut offset = 0;
        while input.bytes.len() - offset >= 8 {
            let size = (get(&input.bytes, offset + 4)? >> 16) as usize;
            ensure!(size >= 8 && size.is_multiple_of(4), "bad frame");
            if offset + size > input.bytes.len() {
                break;
            }
            let b = &mut input.bytes[offset..offset + size];
            if !event
                && self.buttons.enabled()
                && get(b, 4)? as u16 == 0
                && self
                    .objects
                    .ids
                    .get(&get(b, 0)?)
                    .and_then(|id| self.objects.objects.get(id))
                    .is_some_and(|o| o.1.name == "wl_shm")
            {
                self.buttons.pool_fd = input
                    .fds
                    .front()
                    .and_then(|fd| fd.try_clone().ok())
                    .map(Into::into);
            }
            let (send, fds) = self.frame(b, event)?;
            if send {
                let dest = if event { &mut self.down } else { &mut self.up };
                ensure!(fds <= input.fds.len(), "missing Wayland file descriptors");
                dest.fds.extend(input.fds.drain(..fds));
                dest.bytes.extend_from_slice(b);
                if !event {
                    self.finish_button_commit();
                }
            }
            offset += size;
        }
        input.bytes.drain(..offset);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_ids_survive_private_allocations_and_reuse() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        let mut request = Buffer::default();
        let bytes = message(1, 0, &[2]);
        request.bytes.extend(&bytes[..7]);
        r.process(&mut request, false).unwrap();
        assert_eq!(request.bytes.len(), 7);
        request.bytes.extend(&bytes[7..]);
        r.process(&mut request, false).unwrap();
        assert_eq!(get(&r.up.bytes, 20).unwrap(), 3);
        let mut events = Buffer::default();
        events.send(3, 0, &[15]);
        events.send(1, 1, &[3]);
        r.process(&mut events, true).unwrap();
        assert_eq!(get(&r.down.bytes, 0).unwrap(), 2);
        assert_eq!(get(&r.down.bytes, 20).unwrap(), 2);
        assert_eq!(r.objects.new_id(None, "wl_region").unwrap(), 3);
        let len = r.down.bytes.len();
        events.send(1, 1, &[3]);
        r.process(&mut events, true).unwrap();
        assert_eq!(r.down.bytes.len(), len);
    }

    #[test]
    fn only_matching_surfaces_receive_one_pair_and_disable_cleans_up() {
        let mut r = Relay::new(Rules::from([("example".into(), 82)]), false).unwrap();
        r.compositor = 3;
        r.alpha = 4;
        r.blur = 5;
        r.capable = true;
        let initial = r.up.bytes.len();
        r.apply(44).unwrap();
        assert_eq!(r.up.bytes.len(), initial);
        r.windows.insert(
            44,
            Effect {
                app: "example".into(),
                ..Default::default()
            },
        );
        r.request(44, "wl_surface", 1, &message(44, 1, &[22, 0, 0]))
            .unwrap();
        r.apply(44).unwrap();
        let first = r.up.bytes.len();
        assert!(first > initial);
        r.apply(44).unwrap();
        assert_eq!(first, r.up.bytes.len());
        r.update(Rules::new());
        r.apply(44).unwrap();
        assert!(r.windows[&44].alpha.is_none() && r.windows[&44].blur.is_none());
    }

    #[test]
    fn only_primary_toplevels_keep_effects_without_button_tracking() {
        let mut r = Relay::new(Rules::from([("example".into(), 82)]), false).unwrap();
        r.compositor = 3;
        r.alpha = 4;
        r.blur = 5;
        r.capable = true;
        let request = |r: &mut Relay, id, iface, op, args: &[u32]| {
            r.request(id, iface, op, &message(id, op, args)).unwrap();
        };
        for (top, surface) in [(11, 44), (12, 45)] {
            r.roles.insert(top, surface);
            let w = r.windows.entry(surface).or_default();
            w.app = "example".into();
            w.startup.attached = true;
        }
        let commit = |r: &mut Relay, expected| {
            request(r, 45, "wl_surface", 6, &[]);
            let w = &r.windows[&45];
            assert_eq!(w.applied, expected);
            assert_eq!(w.alpha.is_some(), expected.is_some());
            assert_eq!(w.blur.is_some(), expected.is_some());
        };
        request(&mut r, 44, "wl_surface", 6, &[]);
        request(&mut r, 12, "xdg_toplevel", 1, &[11]);
        r.up.bytes.clear();
        commit(&mut r, None);
        assert!(r.up.bytes.is_empty());
        // Some toolkits create a dialog object on every main window.
        request(&mut r, 12, "xdg_toplevel", 1, &[0]);
        request(&mut r, 7, "xdg_wm_dialog_v1", 1, &[70, 12]);
        commit(&mut r, Some(82));
        let alpha = r.windows[&45].alpha.unwrap();
        let blur = r.windows[&45].blur.unwrap();
        r.up.bytes.clear();
        request(&mut r, 70, "xdg_dialog_v1", 1, &[]);
        commit(&mut r, None);
        assert!(
            r.up.bytes
                .ends_with(&[message(alpha, 0, &[]), message(blur, 0, &[])].concat())
        );
        r.update(Rules::from([("example".into(), 67)]));
        commit(&mut r, None);
        request(&mut r, 70, "xdg_dialog_v1", 2, &[]);
        commit(&mut r, Some(67));
        request(&mut r, 70, "xdg_dialog_v1", 1, &[]);
        commit(&mut r, None);
        request(&mut r, 70, "xdg_dialog_v1", 0, &[]);
        commit(&mut r, Some(67));
        request(&mut r, 12, "xdg_toplevel", 1, &[11]);
        commit(&mut r, None);
        assert_eq!(r.windows[&44].applied, Some(82));
    }

    #[test]
    fn menu_blur_uses_only_content_and_preserves_alpha() {
        let mut r = Relay::new(Rules::from([("editor".into(), 75)]), false).unwrap();
        r.compositor = 30;
        r.alpha = 31;
        r.blur = 32;
        r.capable = true;
        r.roles.insert(10, 44);
        let parent = r.windows.entry(44).or_default();
        parent.app = "editor".into();
        parent.startup.attached = true;
        r.apply(44).unwrap();
        r.up.bytes.clear();
        for (xdg, surface, popup) in [(11, 45, 21), (12, 46, 22)] {
            r.request(5, "xdg_wm_base", 2, &message(5, 2, &[xdg, surface]))
                .unwrap();
            r.request(xdg, "xdg_surface", 2, &message(xdg, 2, &[popup, 10, 23]))
                .unwrap();
            if popup == 22 {
                r.request(popup, "xdg_popup", 1, &message(popup, 1, &[7, 8]))
                    .unwrap();
            }
            r.windows.get_mut(&surface).unwrap().startup.attached = true;
            r.apply(surface).unwrap();
            assert!(r.up.bytes.is_empty()); // Unknown margins.
            r.request(xdg, "xdg_surface", 3, &message(xdg, 3, &[12, 8, 220, 180]))
                .unwrap();
            r.apply(surface).unwrap();
        }
        assert!(r.windows[&45].blur.is_none()); // Non-interactive tooltip.
        assert!(r.windows[&46].alpha.is_none());
        let blur = r.windows[&46].blur.unwrap();
        assert!(
            r.up.bytes
                .windows(16)
                .any(|v| v == &message(1, 1, &[12, 8, 220, 180])[8..])
        );
        r.up.bytes.clear();
        r.apply(46).unwrap();
        assert!(r.up.bytes.is_empty());
        r.request(12, "xdg_surface", 3, &message(12, 3, &[12, 8, 250, 190]))
            .unwrap();
        r.apply(46).unwrap();
        assert_eq!(r.windows[&46].blur, Some(blur));
        assert!(
            r.up.bytes
                .windows(16)
                .any(|v| v == &message(1, 1, &[12, 8, 250, 190])[8..])
        );
        r.request(22, "xdg_popup", 0, &message(22, 0, &[])).unwrap();
        assert!(!r.windows.contains_key(&46));
        assert!(r.up.bytes.ends_with(&message(blur, 0, &[])));
        assert_eq!(r.windows[&44].applied, Some(75));
    }

    #[test]
    fn splash_role_stays_opaque_across_rule_changes() {
        let mut r = Relay::new(Rules::from([("app".into(), 82)]), false).unwrap();
        r.compositor = 3;
        r.alpha = 4;
        r.blur = 5;
        r.capable = true;
        r.roles.insert(11, 44);
        r.windows.insert(
            44,
            Effect {
                app: "app".into(),
                ..Default::default()
            },
        );
        let tag = |r: &mut Relay, label: &str| {
            let mut b = message(7, 1, &[11, (label.len() + 1) as u32]);
            b.extend(label.as_bytes());
            b.push(0);
            r.request(7, "xdg_toplevel_tag_manager_v1", 1, &b).unwrap();
        };
        tag(&mut r, "app.splash");
        r.request(44, "wl_surface", 1, &message(44, 1, &[22, 0, 0]))
            .unwrap();
        let before = r.up.bytes.len();
        r.apply(44).unwrap();
        r.update(Rules::from([("app".into(), 60)]));
        r.apply(44).unwrap();
        assert_eq!(before, r.up.bytes.len());
        tag(&mut r, "main window");
        r.apply(44).unwrap();
        assert_eq!(r.windows[&44].applied, Some(60));
        tag(&mut r, "app.login");
        r.apply(44).unwrap();
        assert_eq!(r.windows[&44].applied, None);
        tag(&mut r, "main window");
        r.apply(44).unwrap();
        assert_eq!(r.windows[&44].applied, Some(60));
        tag(&mut r, "SplashScreen");
        r.apply(44).unwrap();
        assert_eq!(r.windows[&44].applied, None);
        assert!(Hint::marker("org.unsplash.app") == Hint::Unknown);
    }

    #[test]
    fn splash_restores_latest_preference_and_forgets_destroyed_decorations() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        let id = r.objects.new_id(Some(10), DECORATION).unwrap();
        let mut w = Effect::default();
        w.startup.app_id = Hint::Splash;
        r.roles.insert(11, 44);
        r.windows.insert(44, w);
        r.request(
            7,
            "zxdg_decoration_manager_v1",
            1,
            &message(7, 1, &[id, 11]),
        )
        .unwrap();
        let request =
            |r: &mut Relay, op, args: &[u32]| r.frame(&mut message(10, op, args), false).unwrap().0;
        assert!(request(&mut r, 1, &[2]));
        r.up.bytes.clear();
        r.apply(44).unwrap();
        r.apply(44).unwrap();
        assert_eq!(r.up.bytes, message(id, 1, &[CLIENT_SIDE]));
        assert!(!request(&mut r, 2, &[]));
        r.up.bytes.clear();
        r.windows.get_mut(&44).unwrap().startup.parent = true;
        r.apply(44).unwrap();
        assert_eq!(r.up.bytes, message(id, 2, &[]));
        assert!(request(&mut r, 1, &[CLIENT_SIDE]));
        r.up.bytes.clear();
        r.windows.get_mut(&44).unwrap().startup.parent = false;
        r.apply(44).unwrap();
        assert!(r.up.bytes.is_empty());
        assert!(!request(&mut r, 1, &[2]));
        r.windows.get_mut(&44).unwrap().startup.app_id = Hint::Unknown;
        assert!(request(&mut r, 2, &[]));
        r.apply(44).unwrap();
        assert!(r.up.bytes.is_empty());
        assert!(request(&mut r, 0, &[]));
        assert!(r.windows[&44].decoration.is_none());
        assert!(!r.roles.contains_key(&id));
    }

    #[test]
    fn stable_xdg_shell_and_bad_frames() {
        assert!(matches!(
            interface("xdg_surface").unwrap().requests[1],
            [Arg::New("xdg_toplevel")]
        ));
        let mut r = Relay::new(Rules::new(), false).unwrap();
        let mut b = Buffer::default();
        b.bytes.resize(8, 0);
        assert!(r.process(&mut b, false).is_err());
    }
}
