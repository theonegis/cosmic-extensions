// SPDX-License-Identifier: GPL-3.0-only
use cosmic::iced::Color;
use glib;
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::{FileExt, OpenOptionsExt},
    path::Path,
};
#[path = "../../cosmic-overlays/src/palette.rs"]
mod palette;

// One fixed record in a root-owned directory. No paths, CSS or usernames from
// the user session are ever interpreted by the greeter.
type Record = [u8; 7];
type Rgb = [u8; 3];

fn rgb(key: &str, group: &str) -> io::Result<Rgb> {
    let color = palette::color(&palette::setting(group, key), "base", "");
    // Glass opacity is controlled by the login UI, not the desktop surface.
    let code = color.get(1..7).ok_or(io::ErrorKind::InvalidData)?;
    let [_, r, g, b] = u32::from_str_radix(code, 16)
        .map_err(|_| io::ErrorKind::InvalidData)?
        .to_be_bytes();
    Ok([r, g, b])
}

pub fn sync(path: &Path) -> io::Result<()> {
    let group = palette::group();
    let [r, g, b] = rgb("accent", group)?;
    let [x, y, z] = rgb("background", group)?;
    let record = [u8::from(group == "Dark/v2"), r, g, b, x, y, z];
    if read(path) == Some(record) {
        return Ok(());
    }
    let file = File::options()
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    file.write_all_at(&record, 0)?;
    file.set_len(record.len() as u64)
}

fn read(path: &Path) -> Option<Record> {
    let mut file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let data = file.metadata().ok()?;
    let mut record = [0; 7];
    if !data.is_file() || data.len() != 7 {
        return None;
    }
    file.read_exact(&mut record).ok()?;
    (record[0] <= 1).then_some(record)
}

fn luminance(rgb: Rgb) -> f64 {
    let [r, g, b] = rgb.map(|v| {
        let x = f64::from(v) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn ink(rgb: Rgb) -> Color {
    let y = luminance(rgb) + 0.05;
    if y / 0.05 >= 1.05 / y {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub glass: Color,
    pub accent: Color,
    pub ink: Color,
    pub mark: Color,
}

pub(crate) const PRESSED_ALPHA: f32 = 0.09;
impl Colors {
    pub(crate) fn panel_tint(self) -> Color {
        let mut tint = self.glass;
        if self.ink == Color::BLACK {
            let lift = |v: f32| v + (1. - v) * 0.5;
            tint.r = lift(tint.r);
            tint.g = lift(tint.g);
            tint.b = lift(tint.b);
            // Preserve the TopBar's wallpaper tint with a legible gray floor.
            tint.a = 0.58;
        } else {
            tint.a = 0.86;
        }
        tint
    }
}

pub fn style(path: &Path) -> Colors {
    let [mode, r, g, b, x, y, z] = read(path).unwrap_or([0, 0, 108, 87, 243, 243, 243]);
    let dark = mode == 1;
    let mut surface = [x, y, z];
    if !surface
        .iter()
        .all(|&v| if dark { v <= 64 } else { v >= 192 })
    {
        surface = surface.map(|c| (c as f32 * 0.24 + if dark { 0. } else { 193.8 }).round() as u8);
    }
    let [x, y, z] = surface;
    Colors {
        glass: Color::from_rgb8(x, y, z).scale_alpha(0.9),
        accent: Color::from_rgb8(r, g, b),
        ink: if dark { Color::WHITE } else { Color::BLACK },
        mark: ink([r, g, b]),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popup_contrast_at_both_wallpaper_extremes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("palette");
        for (mode, base, wall) in [(0, 192, 0.), (1, 64, 255.)] {
            std::fs::write(&path, [mode, 0, 0, 0, base, base, base]).unwrap();
            let colors = style(&path);
            let tint = colors.panel_tint();
            let bg = tint.r * 255. * tint.a + wall * (1. - tint.a);
            if mode == 0 {
                assert!((128. ..=150.).contains(&bg));
            }
            // The pressed row blends the foreground over the background.
            let value = (bg * (1. - PRESSED_ALPHA) + wall * PRESSED_ALPHA).round() as u8;
            let y = luminance([value; 3]) + 0.05;
            let contrast = if colors.ink == Color::BLACK {
                y / 0.05
            } else {
                1.05 / y
            };
            assert!(contrast >= 4.5);
        }
    }
    #[test]
    fn foreground_contrast() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    let rgb = [r, g, b];
                    let y = luminance(rgb) + 0.05;
                    let contrast = if ink(rgb) == Color::BLACK {
                        y / 0.05
                    } else {
                        1.05 / y
                    };
                    assert!(contrast >= 4.5);
                }
            }
        }
    }
    #[test]
    fn cache_is_data_only() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("greeter-theme-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("palette");
        let fallback = style(&path);
        for invalid in [&[2; 7][..], &[1; 6], &[0; 8], b"@import"] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(style(&path), fallback);
        }
        fs::write(&path, [0, 20, 21, 22, 254, 254, 254]).unwrap();
        assert_eq!(style(&path).accent, Color::from_rgb8(20, 21, 22));
        std::os::unix::fs::symlink(&path, dir.join("link")).unwrap();
        assert_eq!(style(&dir.join("link")), fallback);
        fs::remove_dir_all(dir).unwrap();
    }
}
