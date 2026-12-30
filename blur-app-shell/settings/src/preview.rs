// SPDX-License-Identifier: GPL-3.0-only
// Synthetic artwork only. No desktop capture or access to client windows.
use gtk::{gdk, glib};
use image::{Rgb, RgbImage, imageops};
use std::sync::LazyLock;

const SIZE: (u32, u32) = (480, 260);
const PANEL: Rect = Rect(90, 59, 389, 208);
#[derive(Clone, Copy)]
struct Rect(i32, i32, i32, i32);

impl Rect {
    fn rounded(self, x: i32, y: i32, r: i32) -> bool {
        let Self(left, top, right, bottom) = self;
        let dx = (left + r - x).max(x - right + r).max(0);
        let dy = (top + r - y).max(y - bottom + r).max(0);
        dx * dx + dy * dy <= r * r + r
    }
    fn fill(self, image: &mut RgbImage, r: i32, color: [u8; 3]) {
        for y in self.1..=self.3 {
            for x in self.0..=self.2 {
                if self.rounded(x, y, r) {
                    image.put_pixel(x as u32, y as u32, Rgb(color));
                }
            }
        }
    }
}

static BACKDROP: LazyLock<RgbImage> = LazyLock::new(|| {
    let mut bg = RgbImage::from_fn(SIZE.0, SIZE.1, |x, y| {
        let (x, y) = (x as f32, y as f32);
        if ((x - 450.) / 180.5).powi(2) + ((y - 60.) / 150.5).powi(2) <= 1. {
            Rgb([118, 159, 219])
        } else if ((x - 257.5) / 183.).powi(2) + ((y - 90.) / 200.5).powi(2) <= 1. {
            Rgb([150, 130, 206])
        } else {
            Rgb([102, 199, 205])
        }
    });
    Rect(22, 96, 338, 226).fill(&mut bg, 14, [49, 121, 137]);
    Rect(164, 25, 452, 197).fill(&mut bg, 15, [74, 85, 123]);
    for y in [48, 76, 104] {
        Rect(185, y, 423, y + 11).fill(&mut bg, 6, [180, 194, 239]);
    }
    bg
});

pub fn texture(strength: u8, opacity: u8) -> gdk::MemoryTexture {
    let mut bg = BACKDROP.clone();
    let pane = imageops::fast_blur(&bg, strength as f32 * 1.45);
    for y in PANEL.1..=PANEL.3 {
        for x in PANEL.0..=PANEL.2 {
            if !PANEL.rounded(x, y, 16) {
                continue;
            }
            let src = pane.get_pixel(x as u32, y as u32);
            let dst = bg.get_pixel_mut(x as u32, y as u32);
            for (c, tint) in [238u16, 242, 250].iter().enumerate() {
                let alpha = u16::from(opacity);
                dst[c] = ((u16::from(src[c]) * (100 - alpha) + tint * alpha) / 100) as u8;
            }
        }
    }
    for (y, w) in [(82, 127), (110, 237), (131, 186)] {
        Rect(112, y, 112 + w, y + 9).fill(&mut bg, 5, [82, 97, 120]);
    }
    Rect(279, 158, 368, 190).fill(&mut bg, 16, [48, 79, 122]);
    gdk::MemoryTexture::new(
        SIZE.0 as i32,
        SIZE.1 as i32,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from_owned(bg.into_raw()),
        (SIZE.0 * 3) as usize,
    )
}
