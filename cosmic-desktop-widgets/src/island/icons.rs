// Normalize the visible artwork once per app and theme, off the UI thread.
use super::{clips, data};
use cosmic::iced::core::image::Handle;
use image::{RgbaImage, imageops};
use resvg::{tiny_skia, usvg};
use std::{fs, path::Path};

#[derive(Clone, Debug)]
pub struct Badge {
    pub name: String,
    pub image: Option<Handle>,
}
pub fn theme() -> String {
    use cosmic::cosmic_config::{Config, ConfigGet};
    let mode = if cosmic::theme::is_dark() {
        "Dark"
    } else {
        "Light"
    };
    Config::new(&format!("com.system76.CosmicTheme.{mode}"), 2)
        .and_then(|c| c.get::<String>("icon_theme"))
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(cosmic::icon_theme::default)
}
fn load(path: &Path) -> Option<Handle> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let pixels = if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    {
        let mut options = usvg::Options::default();
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&bytes, &options).ok()?;
        let size = tree.size();
        let scale = 128. / size.width().max(size.height());
        let mut pix = tiny_skia::Pixmap::new(128, 128)?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pix.as_mut(),
        );
        RgbaImage::from_fn(128, 128, |x, y| {
            let p = pix.pixels()[(y * 128 + x) as usize].demultiply();
            image::Rgba([p.red(), p.green(), p.blue(), p.alpha()])
        })
    } else {
        clips::decode(&bytes)?.into_rgba8()
    };
    let img = fit(&pixels)?;
    Some(Handle::from_rgba(img.width(), img.height(), img.into_raw()))
}
fn fit(pixels: &RgbaImage) -> Option<RgbaImage> {
    let (mut x0, mut y0) = pixels.dimensions();
    let (mut x1, mut y1) = (0, 0);
    for (x, y, p) in pixels.enumerate_pixels() {
        if p[3] >= 48 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    if x1 == 0 {
        return None;
    }
    let crop = imageops::crop_imm(pixels, x0, y0, x1 - x0, y1 - y0);
    let scale = 64. / (x1 - x0).max(y1 - y0) as f32;
    let dim = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    Some(imageops::resize(
        &*crop,
        dim(x1 - x0),
        dim(y1 - y0),
        imageops::FilterType::Triangle,
    ))
}
pub fn lookup(
    ids: std::collections::HashSet<String>,
    theme: &str,
) -> impl Iterator<Item = (String, Badge)> {
    data::resolver::lookup(ids, theme)
        .into_iter()
        .map(move |(id, info)| {
            let themed = |name: &str| {
                freedesktop_icons::lookup(name)
                    .with_theme(theme)
                    .with_size(128)
                    .find()
                    .and_then(|p| load(&p))
            };
            let image = themed(&id)
                .or_else(|| {
                    info.icon
                        .as_deref()
                        .filter(|p| {
                            !matches!(
                                p.file_stem().and_then(|s| s.to_str()),
                                Some("application-default" | "application-x-executable")
                            )
                        })
                        .and_then(load)
                })
                .or_else(|| match id.as_str() {
                    "cosmic-comp" => themed("preferences-desktop-display"),
                    "cosmic-panel" => themed("preferences-desktop-panel"),
                    _ => None,
                });
            (
                id,
                Badge {
                    name: info.name,
                    image,
                },
            )
        })
}

#[test]
fn visible_bounds_ignore_empty_margins_and_preserve_aspect() {
    let mut icon = RgbaImage::new(100, 100);
    assert!(fit(&icon).is_none());
    icon.put_pixel(0, 0, image::Rgba([0, 0, 0, 14]));
    for y in 30..50 {
        for x in 12..52 {
            icon.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
        }
    }
    assert_eq!(fit(&icon).unwrap().dimensions(), (64, 32));
}
