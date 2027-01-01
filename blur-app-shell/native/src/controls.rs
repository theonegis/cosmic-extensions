// SPDX-License-Identifier: GPL-3.0-only
//! Transparent, input-free symbols. The application paints its own backdrop,
//! borders, hover and pressed states, even over a translucent parent.
use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

const COUNT: u32 = 3;
const SCALE: u32 = 2;

type Size = (u32, u32);

#[derive(Debug, PartialEq)]
pub struct Profile {
    id: &'static str,
    slot: u32,
    height: u32,
    // Offsets from native button centers, in logical coordinates.
    offset: [f32; 3],
    radius: f32,
    minus_y: f32,
    minus_half: f32,
    require_csd: bool,
    min_hints: &'static [Size],
    max_hints: &'static [Size],
    min_hint_width: u32,
    min_geometry: Size,
    exclude: Option<Size>,
}

// Defaults are never selectable. Only exact launcher IDs in PROFILES can
// obtain a profile, and each still needs its own explicit enable marker.
const BASE: Profile = Profile {
    id: "",
    slot: 32,
    height: 32,
    offset: [0.; 3],
    radius: 5.,
    minus_y: -0.5,
    minus_half: 5.,
    require_csd: false,
    min_hints: &[],
    max_hints: &[],
    min_hint_width: 0,
    min_geometry: (0, 0),
    exclude: None,
};

static PROFILES: &[Profile] = &[
    Profile {
        id: "chatgpt",
        height: 36,
        radius: 4.5,
        minus_y: 3.25,
        minus_half: 4.5,
        require_csd: true,
        min_hints: &[(480, 600)],
        max_hints: &[(0, 0)],
        exclude: Some((852, 600)),
        ..BASE
    },
    Profile {
        id: "wechat",
        slot: 44,
        min_hint_width: 500,
        min_geometry: (600, 400),
        ..BASE
    },
    Profile {
        id: "com.rokartur.rscode",
        slot: 46,
        height: 35,
        radius: 6.,
        require_csd: true,
        min_hints: &[(400, 270)],
        max_hints: &[(0, 0), (16384, 16384)],
        ..BASE
    },
    Profile {
        id: "wemeetapp",
        height: 25,
        offset: [1.5, 1., 1.],
        radius: 4.75,
        minus_y: 0.,
        minus_half: 5.5,
        min_hint_width: 300,
        min_geometry: (320, 400),
        ..BASE
    },
    Profile {
        id: "com.follow.clash",
        slot: 46,
        minus_y: 0.5,
        // Flutter changes its minimum size along with the GTK shadow.
        min_hints: &[(380, 400), (368, 388)],
        max_hints: &[(0, 0)],
        ..BASE
    },
];

impl Profile {
    pub fn lookup(id: &str) -> Option<&'static Self> {
        PROFILES.iter().find(|p| p.id == id)
    }

    fn matches(&self, w: &Effect, width: u32, height: u32) -> bool {
        let min = w.startup.min;
        let max = w.startup.max;
        // A frameless client may omit decoration negotiation. A negotiated
        // server frame must always keep the compositor's own controls.
        w.app == self.id
            && (w.controls.client_side || (!self.require_csd && w.decoration.is_none()))
            && (min != max || min == (0, 0))
            && (self.min_hints.is_empty() || self.min_hints.contains(&min))
            && (self.max_hints.is_empty() || self.max_hints.contains(&max))
            && min.0 >= self.min_hint_width
            && width >= self.min_geometry.0.max(min.0)
            && height >= self.min_geometry.1.max(min.1)
            && self.exclude != Some((width, height))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    profile: &'static Profile,
    ink: u32,
}

pub fn themes(path: &Path) -> [PathBuf; 3] {
    let root = path.parent().unwrap().parent().unwrap().join("cosmic");
    ["Mode/v1", "Light/v2", "Dark/v2"]
        .map(|part| root.join(format!("com.system76.CosmicTheme.{part}")))
}

pub fn style(path: &Path, profile: &'static Profile) -> Option<Style> {
    let marker = path.with_file_name(format!("controls-{}", profile.id));
    let meta = marker.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() != 2 {
        return None;
    }
    if fs::read(marker).ok()? != b"3\n" {
        return None;
    }
    let [mode, light, dark] = themes(path);
    let night = fs::read_to_string(mode.join("is_dark"))
        .unwrap_or_default()
        .trim()
        == "true";
    let dir = if night { dark } else { light };
    let fg = fs::read_to_string(dir.join("text_button"))
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            let raw = line
                .trim()
                .strip_prefix("on:")?
                .trim()
                .strip_prefix("\"#")?;
            u32::from_str_radix(raw.get(..6)?, 16).ok()
        })
        .unwrap_or(if night { 0xf5f5f5 } else { 0x2e496e });
    // Premultiplied ARGB. Keep part of the application's own foreground
    // contrast when the application and desktop use opposite color schemes.
    let [_, r, g, b] = fg.to_be_bytes();
    let tint = |v: u8| ((u16::from(v) * 160 + 127) / 255) as u8;
    Some(Style {
        profile,
        ink: u32::from_be_bytes([160, tint(r), tint(g), tint(b)]),
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Face {
    style: Style,
    maximized: bool,
    hover: Option<u32>,
}

impl Face {
    // Draw only the strokes. Applying the parent's opacity to a second
    // background would composite the tint twice and leave a visible seam.
    fn pixel(self, x: f32, y: f32) -> u32 {
        let m = self.style.profile;
        let slot = COUNT - 1 - x as u32 / m.slot;
        if self.hover == Some(slot) {
            return 0;
        }
        let dx = x % m.slot as f32 - m.slot as f32 / 2. + m.offset[slot as usize];
        let dy = y - m.height as f32 / 2.;
        let r = m.radius;
        let outline = |x: f32, y: f32, half: f32| {
            let qx = x.abs() - half + 2.;
            let qy = y.abs() - half + 2.;
            let d = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - 2.;
            d.abs() < 0.75
        };
        let ink = match slot {
            0 => (dx.abs() - dy.abs()).abs() < 1.1 && dx.abs() + dy.abs() < 2. * r - 0.45,
            1 if self.maximized => {
                let h = r - 1.5;
                outline(dx + 1., dy - 1., h)
                    || ((dx > h || dy < -h) && outline(dx - 1., dy + 1., h))
            }
            1 => outline(dx, dy, r - 0.5),
            _ => dx.abs() < m.minus_half && (dy - m.minus_y).abs() < 0.85,
        };
        if ink { self.style.ink } else { 0 }
    }
    fn pixels(self) -> Vec<u8> {
        let m = self.style.profile;
        let width = COUNT * m.slot * SCALE;
        let mut bytes = Vec::with_capacity((width * m.height * SCALE * 4) as usize);
        for y in 0..m.height * SCALE {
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
        let m = style.profile;
        if !style.profile.matches(self, width, height)
            || !self.startup.attached
            || self.startup.parent
            || self.dialog.is_some()
            || self.startup.splash()
            || state.fullscreen
            || width < COUNT * m.slot
            || height < m.height
        {
            return None;
        }
        let left = (x as i32).checked_add((width - COUNT * m.slot) as i32)?;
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
                    let m = face.style.profile;
                    if x / m.slot < COUNT && y < m.height {
                        c.hover = Some(COUNT - 1 - x / m.slot);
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
        let m = face.style.profile;
        let width = COUNT * m.slot;
        let mut next = None;
        if c.face != Some(face) {
            let Ok(buffer) = self.objects.argb_buffer(
                &mut self.up,
                self.shm,
                width * SCALE,
                m.height * SCALE,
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
            self.up.send(tile, 2, &[0, 0, width, m.height]);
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
    fn transparent_between_strokes_and_on_native_hover() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("blur-app-shell/rules.json");
        fs::create_dir(path.parent().unwrap()).unwrap();
        let marker = path.with_file_name("controls-chatgpt");
        for invalid in ["", "3", "2\n", "4\n", "off"] {
            fs::write(&marker, invalid).unwrap();
            assert!(style(&path, Profile::lookup("chatgpt").unwrap()).is_none());
        }
        fs::write(&marker, "3\n").unwrap();
        let [mode, _, dark] = themes(&path);
        fs::create_dir_all(&mode).unwrap();
        fs::create_dir_all(&dark).unwrap();
        fs::write(mode.join("is_dark"), "true").unwrap();
        fs::write(dark.join("text_button"), "    on: \"#AABBCCFF\",").unwrap();
        let style = style(&path, Profile::lookup("chatgpt").unwrap()).unwrap();
        assert_eq!(style.ink, 0xa06b7580);
        let face = Face {
            style,
            maximized: false,
            hover: Some(2),
        };
        assert_eq!(face.pixel(0.5, 35.5), 0);
        assert_eq!(face.pixel(16., 21.), 0);
        assert_eq!(face.pixel(80., 18.), style.ink);
        assert_eq!(face.pixel(48., 14.5), style.ink);
        assert_eq!(face.pixel(48., 18.), 0);
    }

    #[test]
    fn only_explicitly_enabled_profiles_can_draw() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("blur-app-shell/rules.json");
        fs::create_dir(path.parent().unwrap()).unwrap();
        for id in ["", "*", "other", "wechat-helper", "flclash-url-handler"] {
            fs::write(path.with_file_name(format!("controls-{id}")), "3\n").unwrap();
            assert!(Profile::lookup(id).is_none());
        }
        for selected in PROFILES {
            let marker = path.with_file_name(format!("controls-{}", selected.id));
            fs::write(&marker, "3\n").unwrap();
            for candidate in PROFILES {
                assert_eq!(
                    style(&path, candidate).is_some(),
                    selected.id == candidate.id
                );
            }
            fs::remove_file(marker).unwrap();
        }
    }

    #[test]
    fn match_the_launched_app_and_leave_auxiliary_windows_alone() {
        for (id, min, max, login) in [
            ("chatgpt", (480, 600), (0, 0), (852, 600)),
            (
                "com.rokartur.rscode",
                (400, 270),
                (16384, 16384),
                (300, 220),
            ),
            ("wechat", (800, 500), (0, 0), (280, 380)),
            ("com.follow.clash", (380, 400), (0, 0), (300, 220)),
            ("wemeetapp", (377, 550), (0, 0), (377, 669)),
        ] {
            let profile = Profile::lookup(id).unwrap();
            let mut w = Effect {
                app: profile.id.into(),
                ..Default::default()
            };
            w.controls.client_side = matches!(id, "com.rokartur.rscode" | "chatgpt");
            w.startup.min = min;
            w.startup.max = max;
            assert!(profile.matches(&w, 1024, 768));
            w.app = "different".into();
            assert!(!profile.matches(&w, 1024, 768));
            w.app = profile.id.into();
            w.decoration = Some(Decoration::default());
            w.controls.client_side = false;
            assert!(!profile.matches(&w, 1024, 768));
            w.decoration = None;
            w.controls.client_side = true;
            if id != "chatgpt" {
                w.startup.min = login;
                w.startup.max = login;
            }
            assert!(!profile.matches(&w, login.0, login.1));
        }
    }

    #[test]
    fn follows_geometry_and_acknowledged_state_without_stealing_input() {
        let mut r = Relay::new(Rules::new(), false).unwrap();
        r.compositor = 40;
        r.subcompositor = 41;
        r.shm = 42;
        r.profile = Some(Profile::lookup("chatgpt").unwrap());
        r.style = Some(Style {
            profile: Profile::lookup("chatgpt").unwrap(),
            ink: 0xff123456,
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
        commit(&mut r);
        assert!(r.windows[&60].controls.tile.is_some());
        r.style = None;
        commit(&mut r);
        assert!(r.windows[&60].controls.tile.is_none());
    }
}
