// SPDX-License-Identifier: GPL-3.0-only
//! One private relay per Wayland connection. The app and the extension allocate
//! IDs independently; only protocol-declared object references are translated.
#[path = "controls.rs"]
pub mod controls;
#[path = "warp.rs"]
pub mod warp;
use crate::{
    rules::{Rules, key},
    startup::{Startup, splash_marker},
    wire::*,
};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, VecDeque};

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

#[derive(Clone, Copy)]
struct WindowState {
    size: (u32, u32),
    maximized: bool,
    fullscreen: bool,
}

// Only use a configure after the client has acknowledged its serial. Both
// kinds of subsurface must change with the parent's corresponding commit.
#[derive(Default)]
struct Configure {
    latest: Option<WindowState>,
    pending: VecDeque<(u32, Option<WindowState>)>,
    acknowledged: Option<WindowState>,
}
impl Configure {
    fn configure(&mut self, b: &[u8]) -> Result<()> {
        let size = (get(b, 8)?, get(b, 12)?);
        let len = get(b, 16)? as usize;
        let states = b.get(20..20 + len).context("short xdg configure")?;
        let has = |state| {
            states
                .as_chunks::<4>()
                .0
                .iter()
                .any(|v| u32::from_ne_bytes(*v) == state)
        };
        self.latest = Some(WindowState {
            size,
            maximized: has(1),
            fullscreen: has(2),
        });
        Ok(())
    }
    fn serial(&mut self, serial: u32) {
        if self.pending.len() == 64 {
            self.pending.pop_front();
        }
        self.pending.push_back((serial, self.latest));
    }
    fn ack(&mut self, serial: u32) {
        if let Some(index) = self.pending.iter().position(|p| p.0 == serial) {
            self.acknowledged = self.pending[index].1;
            self.pending.drain(..=index);
        }
    }
}
#[derive(Default)]
struct Effect {
    app: String,
    startup: Startup,
    decoration: Option<Decoration>,
    dialog: Option<u32>,
    config: Configure,
    controls: controls::Overlay,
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
    // Immutable shared-memory buffers for the relay's private subsurfaces.
    fn argb_buffer(
        &mut self,
        up: &mut Buffer,
        shm: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<u32> {
        use std::io::Write;
        ensure!(
            pixels.len() == (width * height * 4) as usize,
            "invalid ARGB buffer"
        );
        let mut file = tempfile::tempfile()?;
        file.write_all(pixels)?;
        let pool = self.new_id(None, "wl_shm_pool")?;
        let buffer = self.new_id(None, "wl_buffer")?;
        up.fds.push_back(file.into());
        up.send(shm, 0, &[pool, pixels.len() as u32]);
        up.send(pool, 0, &[buffer, 0, width, height, width * 4, 0]);
        up.send(pool, 1, &[]);
        Ok(buffer)
    }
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
    objects: Objects,
    roles: HashMap<u32, u32>,
    windows: HashMap<u32, Effect>,
    compositor: u32,
    subcompositor: u32,
    shm: u32,
    pixel: u32,
    pub warp: bool,
    pub profile: Option<&'static controls::Profile>,
    pub style: Option<controls::Style>,
    pointer: Option<(u32, u32)>,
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
            profile: None,
            style: None,
            pointer: None,
            alpha: 0,
            blur: 0,
            capable: false,
            up,
            down: Buffer::default(),
        })
    }
    fn global(&mut self, b: &[u8]) -> Result<()> {
        let name = string(b, 12)?;
        let version =
            if self.profile.is_some() && name == "wl_compositor" && get(b, b.len() - 4)? >= 3 {
                3
            } else {
                1
            };
        if self.profile.is_some() && name == "wl_compositor" && version < 3 {
            self.profile = None;
        }
        let target = match name {
            ALPHA => &mut self.alpha,
            BLUR => &mut self.blur,
            "wl_subcompositor" if self.warp || self.profile.is_some() => &mut self.subcompositor,
            "wl_shm" if self.warp || self.profile.is_some() => &mut self.shm,
            "wl_compositor" => &mut self.compositor,
            _ => return Ok(()),
        };
        if *target == 0 {
            *target = self.objects.new_id(None, name)?;
            let mut bind = b.to_vec();
            set(&mut bind, 0, REG);
            let last = bind.len() - 4;
            set(&mut bind, last, version);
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
        let opacity = if w.startup.ready() {
            self.rules.get(&w.app).copied()
        } else {
            None
        };
        if opacity == w.applied {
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

        if !w.owns_alpha {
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
        if !w.owns_blur && w.blur.is_none() {
            let id = self
                .objects
                .new_id(None, "ext_background_effect_surface_v1")?;
            let region = self.objects.new_id(None, "wl_region")?;
            self.up.send(self.blur, 1, &[id, surface]);
            self.up.send(self.compositor, 1, &[region]);
            self.up.send(region, 1, &[0, 0, 1 << 20, 1 << 20]);
            self.up.send(id, 1, &[region]);
            self.up.send(region, 0, &[]);
            w.blur = Some(id);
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
            ("xdg_surface", 3) if self.profile.is_some() => {
                if let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s)) {
                    w.controls.geometry = [get(b, 8)?, get(b, 12)?, get(b, 16)?, get(b, 20)?];
                }
            }
            ("xdg_surface", 4) if self.warp || self.profile.is_some() => {
                if let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s)) {
                    w.config.ack(get(b, 8)?);
                }
            }
            ("xdg_surface", 1) => {
                if let Some(&s) = self.roles.get(&id) {
                    self.roles.insert(get(b, 8)?, s);
                    self.windows.entry(s).or_default();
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
                        w.controls.client_side = false;
                    } else if w.dialog == Some(id) {
                        w.dialog = None;
                    }
                }
            }
            ("xdg_toplevel", 1 | 2 | 3 | 7 | 8) => {
                if let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s)) {
                    match op {
                        1 => w.startup.parent = get(b, 8)? != 0,
                        2 => w.startup.title(string(b, 8)?),
                        3 => {
                            w.app = key(string(b, 8)?);
                            w.startup.splash_id = splash_marker(&w.app);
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
                    w.startup.tagged = splash_marker(string(b, 12)?);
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
            ("xdg_toplevel", 0) | ("xdg_surface", 0) => {
                if let Some(s) = self.roles.remove(&id)
                    && let Some(mut w) = self.windows.remove(&s)
                {
                    w.controls.hide(&mut self.up);
                    w.corners.hide(&mut self.up);
                    w.reset(&mut self.up)
                }
            }
            ("wl_surface", 0) => {
                if let Some(mut w) = self.windows.remove(&id) {
                    w.controls.hide(&mut self.up);
                    w.corners.hide(&mut self.up);
                    w.reset(&mut self.up)
                }
            }
            ("wl_surface", 6) => {
                if self.warp {
                    self.corners(id)?;
                }
                if self.profile.is_some() {
                    self.controls(id)?;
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
            && (self.warp || self.profile.is_some())
            && op == 0
            && let Some(w) = self.roles.get(&id).and_then(|s| self.windows.get_mut(s))
        {
            match iface.name {
                DECORATION => w.controls.client_side = get(b, 8)? == CLIENT_SIDE,
                "xdg_toplevel" => w.config.configure(b)?,
                "xdg_surface" => w.config.serial(get(b, 8)?),
                _ => (),
            }
        }
        if event && self.profile.is_some() && iface.name == "wl_pointer" {
            self.hover(id, op, b)?;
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
            let (send, fds) = self.frame(b, event)?;
            if send {
                let dest = if event { &mut self.down } else { &mut self.up };
                ensure!(fds <= input.fds.len(), "missing Wayland file descriptors");
                dest.fds.extend(input.fds.drain(..fds));
                dest.bytes.extend_from_slice(b);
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
        tag(&mut r, "SplashScreen");
        r.apply(44).unwrap();
        assert_eq!(r.windows[&44].applied, None);
        assert!(!splash_marker("org.unsplash.app"));
    }

    #[test]
    fn splash_restores_latest_preference_and_forgets_destroyed_decorations() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        let id = r.objects.new_id(Some(10), DECORATION).unwrap();
        let mut w = Effect::default();
        w.startup.splash_id = true;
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
        r.windows.get_mut(&44).unwrap().startup.splash_id = false;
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
