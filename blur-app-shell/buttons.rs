// SPDX-License-Identifier: GPL-3.0-only
//! Geometry shared between DAM one-shot calibration and the Wayland relay.
use serde::{Deserialize, Serialize};

pub const WIDTH: usize = 512;
pub const HEIGHT: usize = 144;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub app_id: String,
    pub layout: Layout,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub pitch: f64,
    pub right: f64,
    pub center: f64,
}

impl Layout {
    pub fn valid(self) -> bool {
        (18.0..=140.0).contains(&self.pitch)
            && (0.39..=1.1).contains(&(self.right / self.pitch))
            && (0.34..=1.2).contains(&(self.center / self.pitch))
    }
}
#[derive(Clone, Copy, Debug)]
struct Component {
    cx: f64,
    cy: f64,
    w: f64,
    h: f64,
}
// Limit work to the title bar. A score is accepted only for one distinct
// equally spaced line, outline and cross. Never infer a missing button.
pub fn detect(b: &[u8], w: usize, maximized: bool) -> Option<Layout> {
    if !(60..=WIDTH).contains(&w) || b.len() > w * HEIGHT || !b.len().is_multiple_of(w) {
        return None;
    }
    let h = b.len() / w;
    let mut hits = vec![];
    for light in [true, false] {
        let mut mask: Vec<bool> = b
            .iter()
            .map(|&v| if light { v < 160 } else { v > 95 })
            .collect();
        let mut candidates = [vec![], vec![], vec![]];
        for first in 0..mask.len() {
            if !mask[first] {
                continue;
            }
            let mut points = vec![(first % w, first / w)];
            mask[first] = false;
            let (mut l, mut r, mut t, mut bot) = (w, 0, h, 0);
            let mut pos = 0;
            while pos < points.len() {
                let (x, y) = points[pos];
                pos += 1;
                l = l.min(x);
                r = r.max(x);
                t = t.min(y);
                bot = bot.max(y);
                for a in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    for q in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                        if mask[q * w + a] {
                            mask[q * w + a] = false;
                            points.push((a, q))
                        }
                    }
                }
            }
            let dx = (r + 1 - l) as f64;
            let dy = (bot + 1 - t) as f64;
            if l == 0
                || t == 0
                || r == w - 1
                || bot == h - 1
                || !(5.0..=45.0).contains(&dx)
                || dy > 45.
            {
                continue;
            }
            let c = Component {
                cx: (l + r + 1) as f64 / 2.,
                cy: (t + bot + 1) as f64 / 2.,
                w: dx,
                h: dy,
            };
            let fill = points.len() as f64 / (dx * dy);
            if dx >= dy * 3. && fill > 0.68 {
                candidates[0].push(c);
                continue;
            }
            if (dx / dy - 1.).abs() > 0.24 || !(0.10..0.80).contains(&fill) {
                continue;
            }
            let mut central = 0;
            let mut offdiag = 0;
            let mut sides = [0; 4];
            for (x, y) in &points {
                let u = (*x as f64 + 0.5 - c.cx) / dx;
                let v = (*y as f64 + 0.5 - c.cy) / dy;
                if u.abs() < 0.22 && v.abs() < 0.22 {
                    central += 1
                }
                if (u.abs() - v.abs()).abs() > 0.24 {
                    offdiag += 1
                }
                if v.abs() < 0.24 {
                    if u < -0.26 {
                        sides[0] += 1
                    }
                    if u > 0.26 {
                        sides[1] += 1
                    }
                }
                if u.abs() < 0.24 {
                    if v < -0.26 {
                        sides[2] += 1
                    }
                    if v > 0.26 {
                        sides[3] += 1
                    }
                }
            }
            if (central == 0 || (maximized && offdiag * 4 > points.len()))
                && sides.iter().all(|v| *v >= 1)
            {
                candidates[1].push(c)
            }
            if central > 0 && offdiag * 8 < points.len() {
                candidates[2].push(c)
            }
        }
        if candidates.iter().any(|v| v.len() > 32) {
            return None;
        }
        for a in &candidates[0] {
            for m in &candidates[1] {
                for x in &candidates[2] {
                    let pitch = (x.cx - a.cx) / 2.;
                    if !(18.0..=140.0).contains(&pitch)
                        || x.cy > pitch * 1.2
                        || w as f64 - x.cx > pitch * 1.1
                        || (m.cx - a.cx - pitch).abs() > pitch * 0.075
                        || (m.cy - x.cy).abs() > pitch * 0.08
                        || (a.cy - x.cy).abs() > pitch * 0.22
                    {
                        continue;
                    }
                    if [a.w, m.w, m.h, x.w, x.h]
                        .iter()
                        .any(|v| !(0.16..0.44).contains(&(v / pitch)))
                    {
                        continue;
                    }
                    if !hits.is_empty() {
                        return None;
                    }
                    let layout = Layout {
                        pitch,
                        right: w as f64 - x.cx,
                        center: (m.cy + x.cy) * 0.5,
                    };
                    if layout.valid() {
                        hits.push(layout)
                    }
                }
            }
        }
    }
    hits.pop()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(n: usize, dark: bool) -> Vec<u8> {
        let (ink, bg) = if dark { (230, 30) } else { (30, 230) };
        let mut b = vec![bg; 240 * 80];
        for i in 0..n {
            for y in 0..18 {
                for x in 0..18 {
                    if match i {
                        0 => y > 15,
                        1 => !(2..=15).contains(&x) || !(2..=15).contains(&y),
                        _ => x == y || x + y == 17,
                    } {
                        b[(y + 26) * 240 + 71 + i * 64 + x] = ink;
                    }
                }
            }
        }
        b
    }
    #[test]
    fn low_contrast_and_wide_spacing() {
        for (pitch, right, center) in [(32, 17, 12), (44, 23, 17)] {
            let mut pixels = vec![240; 240 * 60];
            for i in 0..3 {
                for y in 0..9 {
                    for x in 0..9 {
                        if match i {
                            0 => y == 4,
                            1 => x == 0 || y == 0 || x == 8 || y == 8,
                            _ => x == y || x + y == 8,
                        } {
                            pixels
                                [(center + y - 4) * 240 + 240 - right - (2 - i) * pitch + x - 5] =
                                128;
                        }
                    }
                }
            }
            let g = detect(&pixels, 240, false).unwrap();
            assert_eq!(g.pitch, pitch as f64);
        }
    }
    #[test]
    fn three_or_none() {
        for dark in [false, true] {
            let g = detect(&sample(3, dark), 240, false).unwrap();
            assert_eq!((g.pitch, g.right, g.center), (64., 32., 35.));
            assert!(detect(&sample(2, dark), 240, false).is_none());
        }
    }
}
