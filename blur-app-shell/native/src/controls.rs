// SPDX-License-Identifier: GPL-3.0-only
//! ChatGPT's Linux titleBarOverlay at default zoom. Visual only: the original
//! window retains all pointer, touch, drag and accessibility handling.
use super::*;

use std::{
    fs,
    path::{Path, PathBuf},
};

const SLOT: u32 = 32;
const HEIGHT: u32 = 36;
const SCALE: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Style {
    count: u32,
    bg: u32,
    fg: u32,
}

pub fn themes(path: &Path) -> [PathBuf; 3] {
    let root = path.parent().unwrap().parent().unwrap().join("cosmic");
    ["Mode/v1", "Light/v2", "Dark/v2"]
        .map(|part| root.join(format!("com.system76.CosmicTheme.{part}")))
}

pub fn style(path: &Path) -> Option<Style> {
    let marker = path.with_file_name("controls-chatgpt");
    let meta = marker.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() != 2 {
        return None;
    }
    let count = match fs::read(marker).ok()?.as_slice() {
        b"3\n" => 3,
        b"2\n" => 2,
        _ => return None,
    };
    let [mode, light, dark] = themes(path);
    let night = fs::read_to_string(mode.join("is_dark"))
        .unwrap_or_default()
        .trim()
        == "true";
    let dir = if night { dark } else { light };
    let color = |name: &str, field: &str, fallback| {
        let text = fs::read_to_string(dir.join(name)).unwrap_or_default();
        text.lines()
            .find_map(|line| {
                let raw = line
                    .trim()
                    .strip_prefix(field)?
                    .trim()
                    .strip_prefix("\"#")?;
                u32::from_str_radix(raw.get(..6)?, 16).ok()
            })
            .unwrap_or(fallback)
    };
    Some(Style {
        count,
        bg: color(
            "background",
            "base:",
            if night { 0x1b1b1b } else { 0xf3f3f3 },
        ),
        fg: color(
            "text_button",
            "on:",
            if night { 0xf5f5f5 } else { 0x2e496e },
        ),
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Face {
    style: Style,
    maximized: bool,
    hover: Option<u32>,
}

impl Face {
    // Colloid-style 8-unit symbols. Keep the entire strip inside the client
    // controls, including when a window is snapped to another display.
    fn pixel(self, x: f32, y: f32) -> u32 {
        let Style { count, bg, fg } = self.style;
        let right = SLOT as f32 * count as f32 - x;
        let slot = right as u32 / SLOT;
        let (dx, dy) = (right % SLOT as f32 - 16., y - 18.);
        let round = |x: f32, y: f32, h: f32, r: f32| {
            (x.abs() - h + r).max(0.).powi(2) + (y.abs() - h + r).max(0.).powi(2) <= r * r
        };
        let outline = |x, y, h| round(x, y, h, 2.) && !round(x, y, h - 1., 1.);
        let icon = match slot {
            0 => (dx.abs() - dy.abs()).abs() < 0.71 && dx.abs() + dy.abs() < 8.,
            1 if count == 3 && self.maximized => {
                outline(dx - 1., dy - 1., 3.)
                    || (!round(dx - 1., dy - 1., 3., 2.) && outline(dx + 1., dy + 1., 3.))
            }
            1 if count == 3 => outline(dx, dy, 4.),
            _ => dx.abs() < 4. && (dy - 0.5).abs() < 0.5,
        };
        let hover = self.hover == Some(slot) && round(dx, dy, 14., 8.);
        let color = if icon {
            if hover && slot == 0 { 0xffffff } else { fg }
        } else if hover {
            if slot == 0 {
                0xb52b3a
            } else {
                ((bg & 0xf8f8f8) >> 3) * 7 + ((fg & 0xf8f8f8) >> 3)
            }
        } else if !self.maximized
            && right < 10.
            && y < 10.
            && (right - 10.).powi(2) + (y - 10.).powi(2) > 100.
        {
            return 0;
        } else {
            bg
        };
        0xff000000 | color
    }
    fn pixels(self) -> Vec<u8> {
        let width = self.style.count * SLOT * SCALE;
        let mut bytes = Vec::with_capacity((width * HEIGHT * SCALE * 4) as usize);
        for y in 0..HEIGHT * SCALE {
            for x in 0..width {
                let mut sum = [0u16; 4];
                for (u, v) in [(0.25, 0.25), (0.25, 0.75), (0.75, 0.25), (0.75, 0.75)] {
                    let pixel =
                        self.pixel((x as f32 + u) / SCALE as f32, (y as f32 + v) / SCALE as f32);
                    for (s, c) in sum.iter_mut().zip(pixel.to_ne_bytes()) {
                        *s += c as u16;
                    }
                }
                bytes.extend(sum.map(|v| ((v + 2) / 4) as u8));
            }
        }
        bytes
    }
}

#[derive(Default)]
pub(super) struct Overlay {
    pub(super) geometry: [u32; 4],
    pub(super) client_side: bool,
    tile: Option<(u32, u32)>,
    buffer: Option<u32>,
    position: Option<[u32; 2]>,
    face: Option<Face>,
    hover: Option<u32>,
}
impl Overlay {
    pub(super) fn hide(&mut self, up: &mut Buffer) {
        if let Some((tile, sub)) = self.tile.take() {
            up.send(sub, 0, &[]);
            up.send(tile, 0, &[]);
        }
        if let Some(buffer) = self.buffer.take() {
            up.send(buffer, 0, &[]);
        }
        self.face = None;
        self.position = None;
        self.hover = None;
    }
}

impl Effect {
    fn layout(&self, style: Option<Style>) -> Option<([u32; 2], Face)> {
        let style = style?;
        let state = self.config.acknowledged?;
        let [x, y, width, height] = self.controls.geometry;
        // The main BrowserWindow advertises 480x600. Don't decorate auxiliary
        // windows, even if they have the same app id or a matching title.
        if self.app != "chatgpt"
            || !self.controls.client_side
            || !self.startup.attached
            || self.startup.min != (480, 600)
            || self.startup.max != (0, 0)
            || self.startup.parent
            || self.dialog.is_some()
            || self.startup.splash()
            || state.fullscreen
            || width < style.count * SLOT
            || height < HEIGHT
        {
            return None;
        }
        let left = (x as i32).checked_add((width - style.count * SLOT) as i32)?;
        Some((
            [left as u32, y],
            Face {
                style,
                maximized: state.maximized,
                hover: self.controls.hover,
            },
        ))
    }
}

impl Relay {
    // Observe only the hovered slot. Do not retain coordinates or alter events.
    pub(super) fn hover(&mut self, id: u32, op: u16, b: &[u8]) -> Result<()> {
        if op == 0 {
            self.pointer = Some((id, get(b, 12)?));
        }
        if let Some((pointer, surface)) = self.pointer
            && pointer == id
            && op <= 2
        {
            if op == 1 {
                self.pointer = None;
            }
            if let Some(w) = self.windows.get_mut(&surface) {
                let c = &mut w.controls;
                c.hover = None;
                if op != 1
                    && let (Some([left, top]), Some(face)) = (c.position, c.face)
                {
                    let offset = if op == 0 { 16 } else { 12 };
                    let x = (get(b, offset)? as i32 >> 8).wrapping_sub(left as i32) as u32;
                    let y = (get(b, offset + 4)? as i32 >> 8).wrapping_sub(top as i32) as u32;
                    if x / SLOT < face.style.count && y < HEIGHT {
                        c.hover = Some(face.style.count - 1 - x / SLOT);
                    }
                }
            }
        }
        Ok(())
    }
    pub(super) fn controls(&mut self, surface: u32) -> Result<()> {
        let Some(w) = self.windows.get_mut(&surface) else {
            return Ok(());
        };
        let Some((pos, face)) = w.layout(self.style) else {
            w.controls.hide(&mut self.up);
            return Ok(());
        };
        if self.compositor == 0 || self.shm == 0 || self.subcompositor == 0 {
            return Ok(());
        }
        let c = &mut w.controls;
        if c.position == Some(pos) && c.face == Some(face) {
            return Ok(());
        }
        if self.trace {
            eprintln!("native-blur: controls {pos:?} {face:?}");
        }
        let width = face.style.count * SLOT;
        let mut next = None;
        if c.face != Some(face) {
            let Ok(buffer) = self.objects.argb_buffer(
                &mut self.up,
                self.shm,
                width * SCALE,
                HEIGHT * SCALE,
                &face.pixels(),
            ) else {
                c.hide(&mut self.up);
                return Ok(());
            };
            next = Some(buffer);
        }
        let (tile, sub) = if let Some(ids) = c.tile {
            ids
        } else {
            let empty = self.objects.new_id(None, "wl_region")?;
            let tile = self.objects.new_id(None, "wl_surface")?;
            let sub = self.objects.new_id(None, "wl_subsurface")?;
            self.up.send(self.compositor, 1, &[empty]);
            self.up.send(self.compositor, 0, &[tile]);
            self.up.send(self.subcompositor, 1, &[sub, tile, surface]);
            self.up.send(tile, 5, &[empty]);
            self.up.send(empty, 0, &[]);
            self.up.send(tile, 8, &[SCALE]);
            c.tile = Some((tile, sub));
            (tile, sub)
        };
        if c.position != Some(pos) {
            self.up.send(sub, 1, &pos);
            c.position = Some(pos);
        }
        if let Some(buffer) = next {
            self.up.send(tile, 1, &[buffer, 0, 0]);
            self.up.send(tile, 2, &[0, 0, width, HEIGHT]);
            self.up.send(tile, 6, &[]);
            if let Some(old) = c.buffer.replace(buffer) {
                self.up.send(old, 0, &[]);
            }
            c.face = Some(face);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_layouts_and_opaque_button_masks() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("blur-app-shell/rules.json");
        fs::create_dir(path.parent().unwrap()).unwrap();
        let marker = path.with_file_name("controls-chatgpt");
        for invalid in ["", "3", "4\n", "off"] {
            fs::write(&marker, invalid).unwrap();
            assert!(style(&path).is_none());
        }
        fs::write(&marker, "3\n").unwrap();
        let [mode, _, dark] = themes(&path);
        fs::create_dir_all(&mode).unwrap();
        fs::create_dir_all(&dark).unwrap();
        fs::write(mode.join("is_dark"), "true").unwrap();
        fs::write(dark.join("text_button"), "    on: \"#AABBCCFF\",").unwrap();
        let style = style(&path).unwrap();
        assert_eq!(style.fg, 0xaabbcc);
        let face = Face {
            style,
            maximized: false,
            hover: Some(2),
        };
        assert_eq!(face.pixel(0.5, 35.5) >> 24, 255);
        assert_eq!(face.pixel(16., 18.5), 0xffaabbcc);
        assert_eq!(face.pixel(80., 18.), 0xffaabbcc);
        assert_eq!(face.pixel(48., 14.5), 0xffaabbcc);
        assert_eq!(face.pixel(48., 18.), 0xff1b1b1b);
    }

    #[test]
    fn follows_geometry_and_acknowledged_state_without_stealing_input() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        r.compositor = 40;
        r.subcompositor = 41;
        r.shm = 42;
        r.chatgpt = true;
        r.style = Some(Style {
            count: 3,
            bg: 0xffffff,
            fg: 0x123456,
        });
        let mut w = Effect {
            app: "chatgpt".into(),
            ..Default::default()
        };
        w.startup.attached = true;
        w.startup.min = (480, 600);
        w.controls.client_side = true;
        r.windows.insert(60, w);
        r.roles.insert(61, 60);
        let geometry = |r: &mut Relay, width| {
            r.request(61, "xdg_surface", 3, &message(61, 3, &[10, 8, width, 700]))
                .unwrap()
        };
        let state = |r: &mut Relay, flag| {
            let config = &mut r.windows.get_mut(&60).unwrap().config;
            config
                .configure(&message(12, 0, &[1000, 700, 4, flag]))
                .unwrap();
            config.serial(77);
        };
        let commit = |r: &mut Relay| r.request(60, "wl_surface", 6, &[]).unwrap();
        geometry(&mut r, 1000);
        state(&mut r, 4);
        commit(&mut r);
        assert!(r.up.fds.is_empty());
        r.windows.get_mut(&60).unwrap().config.ack(77);
        commit(&mut r);
        let (tile, sub) = r.windows[&60].controls.tile.unwrap();
        assert!(
            r.up.bytes
                .windows(8)
                .any(|b| b == &message(tile, 5, &[0])[..8])
        );
        assert!(
            r.up.bytes
                .windows(16)
                .any(|b| b == message(sub, 1, &[914, 8]))
        );
        r.up.bytes.clear();
        commit(&mut r);
        assert!(r.up.bytes.is_empty());
        geometry(&mut r, 900);
        commit(&mut r);
        assert_eq!(r.up.bytes, message(sub, 1, &[814, 8]));
        assert_eq!(r.up.fds.len(), 1);
        state(&mut r, 1);
        commit(&mut r);
        assert_eq!(r.up.fds.len(), 1);
        r.windows.get_mut(&60).unwrap().config.ack(77);
        commit(&mut r);
        assert_eq!(r.up.fds.len(), 2);
        state(&mut r, 2);
        r.windows.get_mut(&60).unwrap().config.ack(77);
        commit(&mut r);
        assert!(r.windows[&60].controls.tile.is_none());
        state(&mut r, 4);
        r.windows.get_mut(&60).unwrap().config.ack(77);
        for modify in [
            |w: &mut Effect| w.startup.parent = true,
            |w: &mut Effect| w.dialog = Some(1),
            |w: &mut Effect| w.app = "other".into(),
            |w: &mut Effect| w.controls.client_side = false,
        ] {
            let w = r.windows.get_mut(&60).unwrap();
            w.startup.parent = false;
            w.dialog = None;
            w.app = "chatgpt".into();
            modify(w);
            commit(&mut r);
            assert!(r.windows[&60].controls.tile.is_none());
        }
        r.windows.get_mut(&60).unwrap().controls.client_side = true;
        r.style.as_mut().unwrap().count = 2;
        commit(&mut r);
        assert!(
            r.up.bytes
                .windows(16)
                .any(|b| b == message(r.windows[&60].controls.tile.unwrap().1, 1, &[846, 8]))
        );
        r.style = None;
        commit(&mut r);
        assert!(r.windows[&60].controls.tile.is_none());
    }
}
