use gtk::{cairo, gdk_pixbuf::Pixbuf, gio, glib, prelude::*};
use std::{f64::consts::TAU, fs::File, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

const MAX_BYTES: u64 = 2 * 1024 * 1024;

pub fn load(user: &str) -> Option<Pixbuf> {
    load_from(Path::new("/var/lib/AccountsService/icons"), user)
}

fn load_from(dir: &Path, user: &str) -> Option<Pixbuf> {
    // The username is untrusted. Only allow one literal filename in the system cache.
    if Path::new(user).file_name()? != user {
        return None;
    }
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join(user))
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > MAX_BYTES
        || !(data.starts_with(b"\x89PNG\r\n\x1a\n") || data.starts_with(b"\xff\xd8\xff"))
    {
        return None;
    }
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
    Pixbuf::from_stream_at_scale(&stream, 384, 384, true, gio::Cancellable::NONE).ok()
}

pub fn draw(c: &cairo::Context, image: Option<&Pixbuf>) -> Result<(), cairo::Error> {
    c.arc(48., 48., 46., 0., TAU);
    c.clip();
    if let Some(image) = image {
        let w = f64::from(image.width());
        let h = f64::from(image.height());
        let scale = 92. / w.min(h);
        c.save()?;
        c.translate(48., 48.);
        c.scale(scale, scale);
        c.set_source_pixbuf(image, -w / 2., -h / 2.);
        c.source().set_filter(cairo::Filter::Best);
        c.paint()?;
        c.restore()?;
    } else {
        let sky = cairo::LinearGradient::new(30., 0., 64., 93.);
        sky.add_color_stop_rgb(0., 0.46, 0.77, 0.98);
        sky.add_color_stop_rgb(0.62, 0.83, 0.92, 0.96);
        sky.add_color_stop_rgb(1., 1., 0.81, 0.55);
        c.set_source(&sky)?;
        c.paint()?;
        c.set_source_rgb(1., 0.96, 0.77);
        c.arc(62., 32., 10., 0., TAU);
        c.fill()?;
        for (x, y, r, g, b) in [
            (22., 31., 0.25, 0.49, 0.64),
            (82., 43., 0.09, 0.38, 0.50),
            (9., 55., 0.07, 0.25, 0.39),
        ] {
            c.set_source_rgb(r, g, b);
            c.move_to(-2., y + 27.);
            c.line_to(x, y);
            c.line_to(98., y + 34.);
            c.line_to(99., 99.);
            c.line_to(-2., 99.);
            c.fill()?;
        }
    }
    c.set_source_rgba(1., 1., 1., 0.75);
    c.arc(48., 48., 45., 0., TAU);
    c.set_line_width(2.);
    c.stroke()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gdk_pixbuf::Colorspace;
    use std::{env, fs, os::unix::fs::symlink};

    #[test]
    fn loads_only_regular_account_images() {
        let root = glib::mkdtemp(env::temp_dir().join("dam-avatars-XXXXXX")).unwrap();
        let dir = root.join("icons");
        fs::create_dir(&dir).unwrap();
        let sample = Pixbuf::new(Colorspace::Rgb, false, 8, 64, 32).unwrap();
        sample.fill(0xff0000ff);
        let png = sample.save_to_bufferv("png", &[]).unwrap();
        fs::write(dir.join("Luna"), &png).unwrap();
        fs::write(
            dir.join("Sol"),
            sample.save_to_bufferv("jpeg", &[]).unwrap(),
        )
        .unwrap();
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

    #[test]
    fn draws_circular_crop_or_mountain() {
        let sample = Pixbuf::new(Colorspace::Rgb, false, 8, 300, 100).unwrap();
        sample.fill(0xff0000ff);
        sample.new_subpixbuf(100, 0, 100, 100).fill(0x00ff00ff);
        let render = |image| {
            let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 96, 96).unwrap();
            draw(&cairo::Context::new(&surface).unwrap(), image).unwrap();
            let data = surface.data().unwrap();
            let pixel = |x: usize, y: usize| {
                let i = (96 * y + x) * 4;
                u32::from_ne_bytes(data[i..i + 4].try_into().unwrap())
            };
            assert_eq!(pixel(0, 0), 0);
            pixel(12, 48)
        };
        assert_eq!(render(Some(&sample)), 0xff00ff00);
        let fallback = render(None);
        assert_ne!(fallback, 0xff00ff00);
        assert_eq!(fallback >> 24, 0xff);
    }
}
