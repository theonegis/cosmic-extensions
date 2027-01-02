// SPDX-License-Identifier: GPL-3.0-only
//! An opt-in relay owns its input tile and frame copies. Never write client
//! buffers, read DMA-BUFs, change GPU negotiation or capture another window.
use super::*;
use nix::sys::memfd::{MFdFlags, memfd_create};
#[path = "paint.rs"]
mod paint;
use crate::buttons::{Calibration, Layout};
use paint::{Frame, Icons, Size};
use std::{fs::File, io::Write, os::unix::fs::FileExt, rc::Rc};

struct Source {
    file: Rc<File>,
    offset: u64,
    size: Size,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct HitBox {
    left: u32,
    top: u32,
    w: u32,
    h: u32,
    start: u32,
}
impl HitBox {
    fn new(g: Layout, display: Layout, size: Size, scale: u32) -> Self {
        let s = scale.max(1) as f64;
        let left_edge = |p: Layout| ((size.w as f64 - p.right - 2.5 * p.pitch) / s).round() as u32;
        let start = left_edge(display);
        let left = left_edge(g).min(start);
        let radius = (g.pitch * 0.55).min(g.center);
        let top = ((g.center - radius) / s).round() as u32;
        let end = ((size.w as f64 - g.right + g.pitch * 0.5).min(size.w as f64) / s).round() as u32;
        Self {
            left,
            top,
            w: end.max(start + 96) - left,
            h: ((g.center + radius) / s).round() as u32 - top,
            start: start - left,
        }
    }
    fn at(self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return None;
        }
        let slot = (x as u32).checked_sub(self.start)? / 32;
        (slot < 3).then_some(slot)
    }
}

#[derive(Default)]
struct Window {
    top: u32,
    modal: bool,
    scale: u32,
    viewport: Option<(u32, u32)>,
    transformed: bool,
    cropped: bool,
    max: bool,
    fullscreen: bool,
    pending: Option<u32>,
}
#[derive(Default)]
struct Tile {
    parent: u32,
    surface: u32,
    sub: u32,
    rect: HitBox,
    frame: Option<Frame>,
    pointer: Option<u32>,
    hover: Option<u32>,
    pressed: Option<u32>,
}
#[derive(Default)]
pub struct Controls {
    pub(super) tracking: bool,
    config: Option<Calibration>,
    pub(super) pool_fd: Option<File>,
    pools: HashMap<u32, Rc<File>>,
    buffers: HashMap<u32, Source>,
    windows: HashMap<u32, Window>,
    views: HashMap<u32, u32>,
    tile: Tile,
    icons: Option<Icons>,
    warned: bool,
    after_commit: Option<u32>,
    header: Vec<u8>,
}

impl Controls {
    pub fn enabled(&self) -> bool {
        self.config.is_some()
    }
    pub fn enable(&mut self, cal: Calibration) {
        self.tracking = true;
        self.config = Some(cal);
    }
    fn warn(&mut self, reason: &'static str) {
        if self.warned {
            return;
        }
        self.warned = true;
        let Some(cal) = &self.config else { return };
        let msg = format!("{} · {reason}。已保留原按钮和 GPU 设置。", cal.app_id);
        eprintln!("DAM: {msg}");
        std::thread::spawn(move || {
            let _ = std::process::Command::new("/usr/bin/notify-send")
                .args(["--", "DAM 窗口按钮", &msg])
                .status();
        });
    }
    fn primary(&self, windows: &HashMap<u32, Effect>, id: u32) -> bool {
        let Some(cal) = &self.config else {
            return false;
        };
        let Some(win) = windows.get(&id) else {
            return false;
        };
        self.windows.contains_key(&id)
            && win.app == key(&cal.app_id)
            && !win.startup.parent
            && !win.startup.splash()
            && !self.windows[&id].modal
            && (win.startup.max == (0, 0) || win.startup.max != win.startup.min)
    }
}

impl Relay {
    fn private_buffer(&mut self, file: File, size: Size) -> Result<u32> {
        let pool = self.objects.new_id(None, "wl_shm_pool")?;
        let id = self.objects.new_id(None, "wl_buffer")?;
        self.up.fds.push_back(file.into());
        self.up
            .send(self.shm, 0, &[pool, (size.stride * size.h) as u32]);
        self.up.send(
            pool,
            0,
            &[
                id,
                0,
                size.w as u32,
                size.h as u32,
                size.stride as u32,
                (!size.alpha) as u32,
            ],
        );
        self.up.send(pool, 1, &[]);
        Ok(id)
    }
    fn hide_tile(&mut self) {
        let tile = std::mem::take(&mut self.buttons.tile);
        if tile.surface != 0 {
            self.up.send(tile.sub, 0, &[]);
            self.up.send(tile.surface, 0, &[]);
        }
    }
    fn position_tile(&mut self, s: u32, rect: HitBox) -> Result<()> {
        if self.buttons.tile.rect == rect {
            return Ok(());
        }
        let (w, h) = (rect.w as usize, rect.h as usize);
        let file = File::from(memfd_create("dam-window", MFdFlags::MFD_CLOEXEC)?);
        file.set_len((w * h * 4) as u64)?;
        let pixel = self.private_buffer(
            file,
            Size {
                w,
                h,
                stride: w * 4,
                alpha: true,
            },
        )?;
        let t = &mut self.buttons.tile;
        if t.surface == 0 {
            t.parent = s;
            t.surface = self.objects.new_id(None, "wl_surface")?;
            self.up.send(self.compositor, 0, &[t.surface]);
            t.sub = self.objects.new_id(None, "wl_subsurface")?;
            self.up.send(self.subcompositor, 1, &[t.sub, t.surface, s]);
        }
        t.rect = rect;
        t.hover = None;
        t.pressed = None;
        self.up.send(t.sub, 1, &[rect.left, rect.top]);
        self.up.send(t.surface, 1, &[pixel, 0, 0]);
        self.up.send(t.surface, 2, &[0, 0, rect.w, rect.h]);
        self.up.send(t.surface, 6, &[]);
        self.up.send(pixel, 0, &[]);
        Ok(())
    }
    fn copy_frame(&mut self, restore: bool) -> Result<u32> {
        let t = &self.buttons.tile;
        let f = t.frame.as_ref().context("missing title bar")?;
        let mut file = File::from(memfd_create("dam-window", MFdFlags::MFD_CLOEXEC)?);
        if restore {
            file.write_all(&f.data)?
        } else {
            let header = f.paint(
                self.buttons.icons.as_ref().context("missing icons")?,
                t.hover,
                t.pressed,
            );
            file.write_all(&header)?;
            file.write_all(&f.data[header.len()..])?;
        }
        self.private_buffer(file, f.size)
    }
    fn attach_frame(&mut self, id: u32) {
        let t = &self.buttons.tile;
        let r = t.rect;
        self.up.send(t.parent, 1, &[id, 0, 0]);
        self.up.send(t.parent, 2, &[r.left, r.top, r.w, r.h]);
    }
    fn repaint(&mut self, restore: bool) -> Result<()> {
        let s = self.buttons.tile.parent;
        if s == 0
            || !self
                .buttons
                .windows
                .get(&s)
                .is_some_and(|w| w.pending.is_none())
        {
            return Ok(());
        }
        let id = self.copy_frame(restore)?;
        self.attach_frame(id);
        if restore {
            self.hide_tile()
        }
        self.up.send(s, 6, &[]);
        self.up.send(id, 0, &[]);
        Ok(())
    }
    pub fn change_buttons(&mut self, cal: Option<Calibration>) -> Result<()> {
        if self.buttons.config != cal {
            if let Err(e) = self.repaint(true)
                && self.trace
            {
                eprintln!("DAM restore: {e}")
            }
            self.hide_tile();
            self.buttons.config = cal;
            if !self.buttons.enabled() {
                self.buttons = Controls::default();
            }
        }
        Ok(())
    }
    fn replace_frame(&mut self, s: u32, original: u32) -> Result<bool> {
        let c = &mut self.buttons;
        if original == 0 || !c.primary(&self.windows, s) || c.tile.parent != 0 && c.tile.parent != s
        {
            return Ok(false);
        }
        let w = &c.windows[&s];
        if w.fullscreen || self.shm == 0 || self.compositor == 0 || self.subcompositor == 0 {
            return Ok(false);
        }
        let Some(src) = c.buffers.get(&original) else {
            c.warn("当前窗口未使用兼容的共享内存画面");
            return Ok(false);
        };
        let size = src.size;
        let scale = w.scale.max(1);
        if scale > 8 {
            return Ok(false);
        }
        if w.transformed
            || w.cropped
            || w.viewport.is_some_and(|(x, y)| {
                x.checked_mul(scale) != Some(size.w as u32)
                    || y.checked_mul(scale) != Some(size.h as u32)
            })
        {
            c.warn("当前窗口使用了不兼容的缩放或旋转");
            return Ok(false);
        }
        let n = size.stride * size.h.min(crate::buttons::HEIGHT);
        c.header.resize(n, 0);
        src.file.read_exact_at(&mut c.header, src.offset)?;
        let previous = c.tile.frame.take();
        // Animations below an unchanged header need no new glyph search.
        let unchanged = previous
            .as_ref()
            .filter(|f| f.size == size && f.maximized == w.max && f.data[..n] == c.header)
            .map(|f| f.layout);
        let Some(g) =
            unchanged.or_else(|| size.detect(&c.header, c.config.as_ref()?.layout, w.max))
        else {
            return Ok(false);
        };
        let Some(display) = paint::compact(g, scale) else {
            c.warn("标题栏空间不足或缩放比例不兼容");
            return Ok(false);
        };
        let mut data = previous.map(|f| f.data).unwrap_or_default();
        if !c.icons.as_ref().is_some_and(|icons| icons.matches(display)) {
            c.icons = Icons::load(display.pitch.round() as u32);
            if c.icons.is_none() {
                c.warn("未找到完整的 Colloid-Tabler 窗口图标");
                return Ok(false);
            }
        }
        data.resize(size.stride * size.h, 0);
        data[..n].copy_from_slice(&c.header);
        src.file
            .read_exact_at(&mut data[n..], src.offset + n as u64)?;
        let maximized = w.max;
        let rect = HitBox::new(g, display, size, scale);
        self.position_tile(s, rect)?;
        self.buttons.tile.frame = Some(Frame {
            size,
            layout: g,
            display,
            data,
            maximized,
        });
        let id = self.copy_frame(false)?;
        self.attach_frame(id);
        self.buttons.after_commit = Some(id);
        // The pending application buffer was superseded before wl_surface.commit.
        // Only our private copy goes to the compositor. The app can now reuse it.
        self.down.send(self.objects.id(original, true)?, 0, &[]);
        if self.trace {
            eprintln!("DAM controls: {rect:?}")
        }
        Ok(true)
    }
    pub(super) fn button_request(&mut self, id: u32, name: &str, op: u16, b: &[u8]) -> Result<()> {
        let c = &mut self.buttons;
        match (name, op) {
            ("wl_shm", 0) => {
                if let Some(file) = c.pool_fd.take() {
                    c.pools.insert(get(b, 8)?, Rc::new(file));
                }
            }
            ("wl_shm_pool", 0) => {
                if let Some(file) = c.pools.get(&id)
                    && let Some(size) =
                        Size::from_shm(get(b, 16)?, get(b, 20)?, get(b, 24)?, get(b, 28)?)
                {
                    c.buffers.insert(
                        get(b, 8)?,
                        Source {
                            file: file.clone(),
                            offset: get(b, 12)? as u64,
                            size,
                        },
                    );
                }
            }
            ("wl_shm_pool", 1) => {
                c.pools.remove(&id);
            }
            ("wl_buffer", 0) => {
                c.buffers.remove(&id);
            }
            ("wp_viewporter", 1) => {
                c.views.insert(get(b, 8)?, get(b, 12)?);
            }
            ("wp_viewport", 0) => {
                if let Some(w) = c.views.remove(&id).and_then(|s| c.windows.get_mut(&s)) {
                    w.cropped = false;
                    w.viewport = None;
                }
            }
            ("wp_viewport", 1 | 2) => {
                if let Some(w) = c.views.get(&id).and_then(|s| c.windows.get_mut(s)) {
                    if op == 1 {
                        w.cropped = get(b, 8)? as i32 != -256;
                    } else {
                        let x = get(b, 8)?;
                        w.viewport = (x != u32::MAX).then_some((x, get(b, 12)?));
                    }
                }
            }
            ("xdg_dialog_v1", 1 | 2) => {
                if let Some(w) = self.roles.get(&id).and_then(|s| c.windows.get_mut(s)) {
                    w.modal = op == 1;
                }
            }
            ("xdg_surface", 1) => {
                if let Some(s) = self.roles.get(&id) {
                    c.windows.entry(*s).or_default().top = get(b, 8)?;
                }
            }
            ("wl_surface", 7 | 8) => {
                let w = c.windows.entry(id).or_default();
                if op == 7 {
                    w.transformed = get(b, 8)? != 0
                } else {
                    w.scale = get(b, 8)?;
                }
            }
            ("wl_surface", 1) => {
                if let Some(w) = c.windows.get_mut(&id) {
                    w.pending = Some(get(b, 8)?);
                }
            }
            ("wl_surface", 6) => {
                if let Some(original) = c.windows.get_mut(&id).and_then(|w| w.pending.take()) {
                    let ok = match self.replace_frame(id, original) {
                        Ok(v) => v,
                        Err(e) => {
                            if self.trace {
                                eprintln!("DAM controls: {e}")
                            }
                            self.buttons.warn("无法安全绘制按钮");
                            false
                        }
                    };
                    if !ok && self.buttons.tile.parent == id {
                        self.hide_tile()
                    }
                }
            }
            ("xdg_toplevel" | "wl_surface", 0) => {
                let s = if name == "wl_surface" {
                    id
                } else {
                    c.windows
                        .iter()
                        .find(|(_, w)| w.top == id)
                        .map_or(0, |(s, _)| *s)
                };
                c.windows.remove(&s);
                if s != 0 && s == c.tile.parent {
                    self.hide_tile()
                }
            }
            _ => (),
        }
        Ok(())
    }
    pub(super) fn finish_button_commit(&mut self) {
        if let Some(id) = self.buttons.after_commit.take() {
            self.up.send(id, 0, &[])
        }
    }
    pub(super) fn button_event(&mut self, id: u32, name: &str, op: u16, b: &[u8]) -> Result<bool> {
        let c = &mut self.buttons;
        if name == "xdg_toplevel"
            && op == 0
            && let Some(w) = self.roles.get(&id).and_then(|s| c.windows.get_mut(s))
        {
            let states = b.get(20..).context("short configure")?;
            w.max = states.as_chunks::<4>().0.contains(&1u32.to_ne_bytes());
            w.fullscreen = states.as_chunks::<4>().0.contains(&2u32.to_ne_bytes());
        }
        let t = &mut c.tile;
        if name != "wl_pointer" || t.surface == 0 {
            return Ok(false);
        }
        let old = (t.hover, t.pressed);
        let point = |offset| -> Result<_> {
            Ok(t.rect
                .at(get(b, offset)? as i32 >> 8, get(b, offset + 4)? as i32 >> 8))
        };
        match op {
            0 if get(b, 12)? == t.surface => {
                t.pointer = Some(id);
                t.hover = point(16)?;
            }
            1 if get(b, 12)? == t.surface => {
                t.pointer = None;
                t.hover = None;
                t.pressed = None;
            }
            0 | 1 => return Ok(false),
            _ if t.pointer != Some(id) => return Ok(false),
            2 => t.hover = point(12)?,
            3 if get(b, 16)? == 272 => {
                if get(b, 20)? == 1 {
                    t.pressed = t.hover
                } else if let Some(i) = t.pressed.take()
                    && t.hover == Some(i)
                {
                    let w = &c.windows[&t.parent];
                    match i {
                        0 => self.up.send(w.top, 13, &[]),
                        1 => self.up.send(w.top, if w.max { 10 } else { 9 }, &[]),
                        // Same close request as xdg-shell. Let the client ask
                        // to save or hide to tray. Never kill its process.
                        _ => self.down.send(self.objects.id(w.top, true)?, 1, &[]),
                    }
                }
            }
            _ => (),
        }
        if old != (t.hover, t.pressed)
            && let Err(err) = self.repaint(false)
        {
            if self.trace {
                eprintln!("DAM repaint: {err}")
            }
            self.hide_tile();
            self.buttons.warn("无法重绘按钮");
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> Calibration {
        Calibration {
            app_id: "test".into(),
            layout: Layout {
                right: 16.,
                center: 18.,
                pitch: 32.,
            },
        }
    }
    #[test]
    fn widened_source_has_no_invisible_actions() {
        let g = Layout {
            right: 23.,
            center: 17.,
            pitch: 44.,
        };
        let rect = HitBox::new(
            g,
            paint::compact(g, 1).unwrap(),
            Size::from_shm(620, 350, 2480, 0).unwrap(),
            1,
        );
        assert_eq!((rect.left, rect.start, rect.w), (487, 36, 132));
        assert_eq!(rect.at(22, 17), None);
        for i in 0..3 {
            assert_eq!(rect.at(52 + i * 32, 17), Some(i as u32));
        }
    }

    #[test]
    fn geometry_and_cancel() {
        let rect = HitBox::new(
            Layout {
                right: 32.,
                center: 36.,
                pitch: 64.,
            },
            Layout {
                right: 32.,
                center: 36.,
                pitch: 64.,
            },
            Size::from_shm(1200, 800, 4800, 0).unwrap(),
            2,
        );
        assert_eq!(rect.left, 504);
        for (x, n) in [
            (-1, None),
            (0, Some(0)),
            (31, Some(0)),
            (32, Some(1)),
            (95, Some(2)),
            (96, None),
        ] {
            assert_eq!(rect.at(x, 12), n)
        }
        assert_eq!(rect.at(12, -1), None);
        assert_eq!(rect.at(12, 36), None);
    }
    #[test]
    fn only_matching_press_and_release_send_a_window_action() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        let top = r.objects.new_id(Some(12), "xdg_toplevel").unwrap();
        let w = r.buttons.windows.entry(55).or_default();
        w.top = top;
        // An outstanding attach defers repaint so only the actions appear here.
        w.pending = Some(11);
        let t = &mut r.buttons.tile;
        t.surface = 66;
        t.parent = 55;
        t.rect = HitBox {
            left: 0,
            top: 0,
            w: 96,
            start: 0,
            h: 35,
        };
        r.up.bytes.clear();
        let pointer = |r: &mut Relay, op, args: &[u32]| {
            assert!(
                r.button_event(17, "wl_pointer", op, &message(17, op, args))
                    .unwrap()
            );
        };
        pointer(&mut r, 0, &[7, 66, 80 * 256, 15 * 256]);
        pointer(&mut r, 3, &[8, 1, 272, 1]);
        pointer(&mut r, 2, &[2, 7 * 256, 10 * 256]);
        pointer(&mut r, 3, &[9, 3, 272, 0]);
        assert!(r.down.bytes.is_empty() && r.up.bytes.is_empty());
        for (x, max, op) in [
            (8, false, 13),
            (45, false, 9),
            (45, true, 10),
            (82, false, 0),
        ] {
            r.buttons.windows.get_mut(&55).unwrap().max = max;
            pointer(&mut r, 2, &[4, x * 256, 10 * 256]);
            pointer(&mut r, 3, &[10, 5, 272, 1]);
            pointer(&mut r, 3, &[11, 6, 272, 0]);
            if op == 0 {
                assert_eq!(r.down.bytes, message(12, 1, &[]));
                assert!(r.up.bytes.is_empty());
            } else {
                assert_eq!(r.up.bytes, message(top, op, &[]));
                r.up.bytes.clear();
            }
        }
    }
    #[test]
    fn unsupported_buffers_and_secondary_windows_stay_native() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        r.buttons.enable(profile());
        r.buttons.windows.entry(66).or_default().top = 67;
        r.windows.entry(66).or_default().app = "test".into();
        assert!(r.buttons.primary(&r.windows, 66));
        r.buttons.windows.get_mut(&66).unwrap().modal = true;
        assert!(!r.buttons.primary(&r.windows, 66));
        r.buttons.windows.get_mut(&66).unwrap().modal = false;
        r.windows.get_mut(&66).unwrap().startup.parent = true;
        assert!(!r.buttons.primary(&r.windows, 66));
        r.windows.get_mut(&66).unwrap().startup.parent = false;
        r.buttons.warned = true;
        r.shm = 3;
        r.compositor = 4;
        r.subcompositor = 5;
        let orig = r.up.bytes.clone();
        assert!(!r.replace_frame(66, 502).unwrap());
        assert_eq!(r.up.bytes, orig);
        assert_eq!(r.buttons.tile.surface, 0);
        assert!(Size::from_shm(1400, 860, 3200, 0).is_none());
        assert!(Size::from_shm(1400, 860, 5600, 7).is_none());
    }
}
