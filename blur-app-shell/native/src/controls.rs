// SPDX-License-Identifier: GPL-3.0-only
//! Input-free COSMIC buttons. Only the three discs cover client pixels.
//! The application's own title bar and input handling remain in place.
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
        require_csd: true,
        min_hints: &[(400, 270)],
        max_hints: &[(0, 0), (16384, 16384)],
        ..BASE
    },
    Profile {
        id: "wemeetapp",
        height: 25,
        offset: [1.5, 1., 1.],
        min_hint_width: 300,
        min_geometry: (320, 400),
        ..BASE
    },
    Profile {
        id: "com.follow.clash",
        slot: 46,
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
    base: u32,
    hover: u32,
    close: u32,
    close_ink: u32,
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
    let color = |file: &str, key: &str, fallback: u32| {
        let data = fs::read_to_string(dir.join(file)).unwrap_or_default();
        let rgb = data
            .lines()
            .find_map(|line| {
                let hex = line.trim().strip_prefix(key)?.trim().strip_prefix("\"#")?;
                u32::from_str_radix(hex.get(..6)?, 16).ok()
            })
            .unwrap_or(fallback);
        0xff000000 | rgb
    };
    let ink = color(
        "text_button",
        "on:",
        if night { 0xf5f5f5 } else { 0x2e496e },
    );
    let surface = color(
        "background",
        "base:",
        if night { 0x1b1b1b } else { 0xf3f3f3 },
    );
    // Resolve the tint against the theme once, not against the application's
    // glyphs. Alpha must remain opaque throughout the native glyph bounds.
    let tint = |weight: u32| {
        let mut channels = surface.to_be_bytes();
        for (c, fg) in channels.iter_mut().zip(ink.to_be_bytes()) {
            *c = ((u32::from(*c) * (100 - weight) + u32::from(fg) * weight + 50) / 100) as u8;
        }
        u32::from_be_bytes(channels)
    };
    Some(Style {
        profile,
        ink,
        base: tint(if night { 17 } else { 10 }),
        hover: tint(if night { 29 } else { 22 }),
        close: color("destructive_button", "hover:", 0xb52b3a),
        close_ink: color("destructive_button", "on:", 0xffffff),
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Face {
    style: Style,
    maximized: bool,
    hover: Option<u32>,
}

impl Face {
    fn pixel(self, x: f32, y: f32) -> u32 {
        let m = self.style.profile;
        let slot = COUNT - 1 - x as u32 / m.slot;
        let dx = x % m.slot as f32 - m.slot as f32 / 2. + m.offset[slot as usize];
        let dy = y - m.height as f32 / 2.;
        if dx * dx + dy * dy > 11. * 11. {
            return 0;
        }
        let (fg, bg) = match (self.hover == Some(slot), slot) {
            (true, 0) => (self.style.close_ink, self.style.close),
            (true, _) => (self.style.ink, self.style.hover),
            _ => (self.style.ink, self.style.base),
        };
        // Rounded line caps, centered minus and a single glyph scale for all apps.
        let square = |x: f32, y: f32, half: f32| {
            let qx = x.abs() - half + 1.5;
            let qy = y.abs() - half + 1.5;
            qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - 1.5
        };
        let ink = match slot {
            0 => {
                let t = ((dx.abs() + dy.abs()) * 0.5).min(4.);
                (dx.abs() - t).hypot(dy.abs() - t) <= 0.75
            }
            1 if self.maximized => {
                let front = square(dx - 1.5, dy - 1.5, 3.5);
                front.abs() <= 0.75
                    || (front > 0.75 && square(dx + 1.5, dy + 1.5, 3.5).abs() <= 0.75)
            }
            1 => square(dx, dy, 4.75).abs() <= 0.75,
            _ => (dx.abs() - 4.25).max(0.).hypot(dy) <= 0.75,
        };
        if ink { fg } else { bg }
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
    fn opaque_buttons_cover_native_symbols_even_on_hover() {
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
        assert_eq!(style.ink, 0xffaabbcc);
        for profile in PROFILES {
            let style = Style { profile, ..style };
            for maximized in [false, true] {
                for hover in [None, Some(0), Some(1), Some(2)] {
                    let face = Face {
                        style,
                        maximized,
                        hover,
                    };
                    for i in 0..3 {
                        let x = profile.slot as f32 * (i as f32 + 0.5);
                        let y = profile.height as f32 / 2.;
                        for dx in [-6., 0., 6.] {
                            for dy in [-6., 0., 6.] {
                                assert_eq!(face.pixel(x + dx, y + dy) >> 24, 255, "{}", profile.id);
                            }
                        }
                        assert_eq!(face.pixel(x + 13., y), 0);
                        assert_eq!(face.pixel(x + 9., y + 9.), 0);
                        assert_ne!(face.pixel(x, y + 8.), 0);
                    }
                }
            }
        }
        let face = Face {
            style,
            maximized: false,
            hover: None,
        };
        assert_eq!(face.pixel(16., 18.), style.ink);
        assert_ne!(face.pixel(16., 21.), style.ink);
        assert_ne!(face.pixel(48., 18.), style.ink);
        assert_eq!(face.pixel(80., 18.), style.ink);
        let close = Face {
            hover: Some(0),
            ..face
        };
        assert_ne!(close.pixel(80., 25.), face.pixel(80., 25.));
        assert_eq!(close.pixel(16., 25.), face.pixel(16., 25.));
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
            base: 0xffdddddd,
            hover: 0xffbbbbbb,
            close: 0xffaa0000,
            close_ink: 0xffffffff,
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
