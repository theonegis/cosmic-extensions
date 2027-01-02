// SPDX-License-Identifier: GPL-3.0-only
use crate::buttons::{self, Layout};
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Size {
    pub w: usize,
    pub h: usize,
    pub stride: usize,
    pub alpha: bool,
}

impl Size {
    pub fn from_shm(w: u32, h: u32, stride: u32, format: u32) -> Option<Self> {
        if !(240..=8192).contains(&w)
            || !(100..=8192).contains(&h)
            || stride < w * 4
            || stride as u64 * h as u64 > 128 * 1024 * 1024
            || format > 1
        {
            return None;
        }
        Some(Self {
            w: w as _,
            h: h as _,
            stride: stride as _,
            alpha: format == 0,
        })
    }
    pub fn detect(self, data: &[u8], profile: Layout, maximized: bool) -> Option<Layout> {
        let w = self.w.min(buttons::WIDTH);
        let h = self.h.min(buttons::HEIGHT);
        let mut gray = Vec::with_capacity(w * h);
        for row in data.chunks_exact(self.stride).take(h) {
            for p in row[4 * (self.w - w)..4 * self.w].as_chunks::<4>().0 {
                gray.push(if self.alpha && p[3] < 245 {
                    127
                } else {
                    ((29 * p[0] as u32 + 150 * p[1] as u32 + 77 * p[2] as u32) >> 8) as u8
                });
            }
        }
        let found = buttons::detect(&gray, w, maximized)?;
        // Use proportions, never screenshot coordinates or absolute DPI.
        let ratio = found.pitch / profile.pitch;
        let close = |a: f64, b: f64| (a - ratio * b).abs() <= 2. + found.pitch * 0.10;
        if !close(found.right, profile.right)
            || !close(found.center, profile.center)
            || found.right + 2.5 * found.pitch >= self.w as f64
            || found.center + found.pitch * 0.55 >= self.h as f64
        {
            return None;
        }
        Some(found)
    }
}

// A logical 32 px slot with a 22 px disc. Only compact into space already
// owned by the three buttons. Never grow left into an adjacent pin or menu.
pub(super) fn compact(g: Layout, scale: u32) -> Option<Layout> {
    let pitch = 32. * scale as f64;
    if g.pitch + 1. < pitch || g.pitch > pitch * 1.75 || g.center < pitch * 0.36 {
        return None;
    }
    Some(Layout {
        pitch,
        right: pitch * 0.5 + (g.right - g.pitch * 0.5).max(0.).round(),
        center: g.center,
    })
}

pub(super) struct Icons {
    pitch: u32,
    masks: Vec<tiny_skia::Pixmap>,
}

impl Icons {
    pub fn load(pitch: u32) -> Option<Self> {
        let dir = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")))?
            .join("icons/Colloid-Tabler/actions/symbolic");
        let mut masks = Vec::new();
        for name in ["minimize", "maximize", "restore", "close"] {
            let path = dir.join(format!("window-{name}-symbolic.svg"));
            let svg = fs::read(path).ok()?;
            let tree = usvg::Tree::from_data(&svg, &usvg::Options::default()).ok()?;
            let factor = if matches!(name, "maximize" | "restore") {
                0.375
            } else {
                0.5
            };
            let n = (pitch as f64 * factor).round() as u32;
            let mut mask = tiny_skia::Pixmap::new(n, n)?;
            resvg::render(
                &tree,
                tiny_skia::Transform::from_scale(
                    n as f32 / tree.size().width(),
                    n as f32 / tree.size().height(),
                ),
                &mut mask.as_mut(),
            );
            masks.push(mask);
        }
        Some(Self { pitch, masks })
    }
    pub fn matches(&self, g: Layout) -> bool {
        self.pitch == g.pitch.round() as u32
    }
}

// Keep the application's frame pristine. Repaint from these pixels on every
// state transition, so a press cannot progressively darken the background.
pub(super) struct Frame {
    pub size: Size,
    pub data: Vec<u8>,
    pub layout: Layout,
    pub display: Layout,
    pub maximized: bool,
}
impl Frame {
    // Remove only the old glyphs. Interpolate between untouched pixels
    // on each scanline so gradients and the alpha channel stay continuous.
    fn clear_originals(&self, out: &mut [u8]) {
        let g = self.layout;
        let half = (0.27 * g.pitch).ceil();
        for i in 0..3 {
            let cx = self.size.w as f64 - g.right - i as f64 * g.pitch;
            let l = (cx - half).floor() as usize;
            let r = (cx + half).ceil() as usize;
            for row in out
                .chunks_exact_mut(self.size.stride)
                .take((g.center + half).ceil() as usize)
                .skip((g.center - half).floor() as usize)
            {
                for x in l + 1..r {
                    for k in 0..4 {
                        let (a, b) = (row[l * 4 + k] as usize, row[r * 4 + k] as usize);
                        row[x * 4 + k] =
                            ((a * (r - x) + b * (x - l) + (r - l) / 2) / (r - l)) as u8;
                    }
                }
            }
        }
    }
    pub fn paint(&self, icons: &Icons, hover: Option<u32>, pressed: Option<u32>) -> Vec<u8> {
        let g = self.display;
        let r = g.pitch * (11. / 32.);
        let bottom = g.center + r.max((0.27 * self.layout.pitch).ceil()) + 1.;
        let mut out = self.data[..self.size.stride * bottom.ceil() as usize].to_vec();
        self.clear_originals(&mut out);
        for i in 0..3u32 {
            let cx = self.size.w as f64 - g.right - (2 - i) as f64 * g.pitch;
            let mask = &icons.masks[match i {
                0 => 0,
                1 => 1 + self.maximized as usize,
                _ => 3,
            }];
            let n = mask.width() as i32;
            let amt = if hover != Some(i) {
                0.047
            } else if pressed == hover {
                0.23
            } else {
                0.145
            };
            for y in (g.center - r).floor() as usize..(g.center + r).ceil() as usize {
                let offset = |x: usize| y * self.size.stride + x * 4;
                let mut bg = [0.; 3];
                for k in 0..3 {
                    let mut line = [0; 5];
                    for (u, v) in line.iter_mut().enumerate() {
                        let x = (cx - g.pitch * (0.46 - u as f64 * 0.017)) as usize;
                        *v = out[offset(x) + k];
                    }
                    line.sort_unstable();
                    bg[k] = line[2] as f64;
                }
                let ink = if bg[2] * 3. + bg[1] * 6. + bg[0] < 1280. {
                    255.
                } else {
                    0.
                };
                for x in (cx - r).floor() as usize..(cx + r).ceil() as usize {
                    let a = (r + 0.5 - (x as f64 + 0.5 - cx).hypot(y as f64 + 0.5 - g.center))
                        .clamp(0., 1.);
                    if a == 0. {
                        continue;
                    }
                    let u = x as i32 - (cx.round() as i32 - n / 2);
                    let v = y as i32 - (g.center.round() as i32 - n / 2);
                    let glyph = if (0..n).contains(&u) && (0..n).contains(&v) {
                        mask.pixels()[(v * n + u) as usize].alpha() as f64 / 255.
                    } else {
                        0.
                    };
                    let base = offset(x);
                    for k in 0..3 {
                        let fill = bg[k] + (ink - bg[k]) * amt;
                        let color = fill + (ink - fill) * glyph;
                        out[base + k] = ((1. - a) * out[base + k] as f64 + a * color).round() as u8;
                    }
                    out[base + 3] = 255;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_spacing_and_gradient_repair() {
        let size = Size::from_shm(420, 120, 1680, 0).unwrap();
        for scale in [1, 2] {
            for pitch in [32., 44., 46.] {
                let s = scale as f64;
                let g = Layout {
                    pitch: pitch * s,
                    right: pitch * s * 0.5,
                    center: 17. * s,
                };
                let display = compact(g, scale).unwrap();
                assert_eq!(display.pitch, 32. * s);
                assert_eq!(display.right, 16. * s);
                let mut base = vec![255; size.stride * size.h];
                for row in base.chunks_exact_mut(size.stride) {
                    for x in (size.w - 255)..size.w {
                        row[x * 4] = (size.w - x) as u8;
                    }
                }
                let mut data = base.clone();
                for i in 0..3 {
                    let x = size.w - (g.right + i as f64 * g.pitch) as usize;
                    for y in 12 * scale..22 * scale {
                        let mid = y as usize * size.stride + x * 4;
                        data[mid - 20 * scale as usize..mid + 20 * scale as usize].fill(0);
                    }
                }
                let frame = Frame {
                    size,
                    data: data.clone(),
                    layout: g,
                    display,
                    maximized: false,
                };
                frame.clear_originals(&mut data);
                assert!(data == base, "pitch={pitch} scale={scale}");
            }
        }
        assert!(
            compact(
                Layout {
                    pitch: 24.,
                    right: 12.,
                    center: 14.
                },
                1
            )
            .is_none()
        );
    }
}
