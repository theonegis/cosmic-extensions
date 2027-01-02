// SPDX-License-Identifier: GPL-3.0-only
use cosmic::iced::widget::image::Handle;
use image::{DynamicImage, imageops::FilterType};
use std::{fs::File, io::Read, os::unix::fs::OpenOptionsExt, path::Path};
const MAX_BYTES: u64 = 2 * 1024 * 1024;
pub fn load(user: &str) -> Option<DynamicImage> {
    load_from(Path::new("/var/lib/AccountsService/icons"), user)
}
fn load_from(dir: &Path, user: &str) -> Option<DynamicImage> {
    if Path::new(user).file_name()? != user {
        return None;
    }
    picture(&dir.join(user))
}
pub fn picture(path: &Path) -> Option<DynamicImage> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let stat = file.metadata().ok()?;
    if !stat.is_file() || stat.len() > MAX_BYTES {
        return None;
    }
    let mut data = vec![];
    file.take(MAX_BYTES + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > MAX_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::Png)
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}
pub fn handle(image: DynamicImage) -> Handle {
    let rgba = image.into_rgba8();
    Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw())
}
pub fn portrait(user: &str) -> Handle {
    match load(user) {
        Some(photo) => handle(photo.resize_to_fill(368, 368, FilterType::Lanczos3)),
        None => mountain(),
    }
}
fn mountain() -> Handle {
    use tiny_skia::*;
    let mut pixels = Pixmap::new(368, 368).unwrap();
    let scale = Transform::from_scale(4., 4.);
    let mut paint = Paint {
        shader: LinearGradient::new(
            Point::from_xy(28., -2.),
            Point::from_xy(62., 91.),
            vec![
                GradientStop::new(0., Color::from_rgba8(117, 196, 250, 255)),
                GradientStop::new(0.62, Color::from_rgba8(212, 235, 245, 255)),
                GradientStop::new(1., Color::from_rgba8(255, 207, 140, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        ..Default::default()
    };
    pixels.fill_rect(
        Rect::from_xywh(0., 0., 92., 92.).unwrap(),
        &paint,
        scale,
        None,
    );
    paint.set_color_rgba8(255, 245, 196, 255);
    pixels.fill_path(
        &PathBuilder::from_circle(60., 30., 10.).unwrap(),
        &paint,
        FillRule::Winding,
        scale,
        None,
    );
    for (x, y, r, g, b) in [
        (20., 29., 64, 125, 163),
        (80., 41., 23, 97, 128),
        (7., 53., 18, 64, 99),
    ] {
        let mut p = PathBuilder::new();
        p.move_to(-4., y + 27.);
        p.line_to(x, y);
        p.line_to(96., y + 34.);
        p.line_to(97., 97.);
        p.line_to(-4., 97.);
        p.close();
        paint.set_color_rgba8(r, g, b, 255);
        pixels.fill_path(&p.finish().unwrap(), &paint, FillRule::Winding, scale, None);
    }
    Handle::from_rgba(368, 368, pixels.take())
}
#[cfg(test)]
mod tests {
    use super::*;

    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn loads_only_regular_account_images() {
        let root = tempfile::tempdir().unwrap().keep();
        let dir = root.join("icons");
        fs::create_dir(&dir).unwrap();
        let sample = DynamicImage::new_rgb8(64, 32);
        let encode = |format| {
            let mut data = std::io::Cursor::new(Vec::new());
            sample.write_to(&mut data, format).unwrap();
            data.into_inner()
        };
        let png = encode(image::ImageFormat::Png);
        fs::write(dir.join("Luna"), &png).unwrap();
        fs::write(dir.join("Sol"), encode(image::ImageFormat::Jpeg)).unwrap();
        fs::write(dir.join("broken"), b"\x89PNG\r\n\x1a\n").unwrap();
        fs::write(root.join("outside"), &png).unwrap();
        symlink(root.join("outside"), dir.join("link")).unwrap();
        fs::copy(dir.join("Luna"), dir.join("huge")).unwrap();
        File::options()
            .write(true)
            .open(dir.join("huge"))
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();

        for user in ["Luna", "Sol"] {
            let image = load_from(&dir, user).unwrap();
            assert_eq!(image.width(), image.height() * 2);
        }
        for user in [
            "",
            ".",
            "..",
            "missing",
            "broken",
            "link",
            "huge",
            "./Luna",
            "../outside",
            root.join("outside").to_str().unwrap(),
        ] {
            assert!(load_from(&dir, user).is_none(), "{user}");
        }
        fs::remove_dir_all(root).unwrap();
    }
}
