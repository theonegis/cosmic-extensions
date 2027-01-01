// SPDX-License-Identifier: GPL-3.0-only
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

fn ink(rgb: Rgb) -> &'static str {
    let y = luminance(rgb) + 0.05;
    if y / 0.05 >= 1.05 / y {
        "black"
    } else {
        "white"
    }
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn style(path: &Path) -> String {
    let defs=match read(path) {
        Some([mode,r,g,b,x,y,z]) => {
            let accent = [r,g,b];
            let surface = [x,y,z];
            let (paper,text) = if mode==1 { ("black","white") } else { ("white","black") };
            // Clamp extreme custom surface tones before adding transparency.
            let surface = if (mode==1 && surface.iter().all(|&c|c<=64))
                || (mode==0 && surface.iter().all(|&c|c>=192)) {hex(surface)}
                else {format!("mix({},{paper},0.76)",hex(surface))};
            format!("@define-color glass {surface}; @define-color ink {text}; @define-color accent {}; @define-color mark {};",hex(accent),ink(accent))
        }
        None => "@define-color glass @theme_bg_color; @define-color ink @theme_fg_color; @define-color accent @theme_selected_bg_color; @define-color mark @theme_selected_fg_color;".into()
    };
    format!("{defs}\n{}", include_str!("style.css"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foreground_contrast() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    let rgb = [r, g, b];
                    let y = luminance(rgb) + 0.05;
                    let contrast = if ink(rgb) == "black" {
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
        assert!(style(&path).contains("accent #141516;"));
        std::os::unix::fs::symlink(&path, dir.join("link")).unwrap();
        assert_eq!(style(&dir.join("link")), fallback);
        fs::remove_dir_all(dir).unwrap();
    }
}
