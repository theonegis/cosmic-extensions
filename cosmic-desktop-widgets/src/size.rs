use super::Pos;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl Size {
    pub const ALL: [Self; 4] = [Self::ExtraLarge, Self::Large, Self::Medium, Self::Small];
    pub fn label(self) -> &'static str {
        match self {
            Self::ExtraLarge => "超大",
            Self::Large => "大",
            Self::Medium => "中",
            Self::Small => "小",
        }
    }
    fn unit(self) -> i32 {
        match self {
            Self::Small => 44,
            Self::Medium => 66,
            Self::Large => 76,
            Self::ExtraLarge => 88,
        }
    }
    pub fn width(self) -> i32 {
        self.unit() * 6
    }
    pub fn height(self) -> i32 {
        self.unit() * 5
    }
    pub fn scale(self) -> f32 {
        self.unit() as f32 / Self::Medium.unit() as f32
    }
    pub fn radius(self) -> u32 {
        (22. * self.scale()).round() as u32
    }
}

impl Pos {
    pub fn clamp(self, screen: (i32, i32), size: Size) -> Self {
        Self {
            x: self.x.clamp(0, (screen.0 - size.width()).max(0)),
            y: self.y.clamp(0, (screen.1 - size.height()).max(0)),
        }
    }
}

pub fn layout(screen: (i32, i32), sizes: [Size; 2]) -> [Pos; 2] {
    let right = screen.0 - 32;
    let y = 64;
    let first = Pos {
        x: right - sizes[0].width(),
        y,
    };
    let second = if screen.1 >= y + sizes[0].height() + sizes[1].height() + 64 {
        Pos {
            x: right - sizes[1].width(),
            y: y + sizes[0].height() + 16,
        }
    } else {
        Pos {
            x: first.x - sizes[1].width() - 16,
            y,
        }
    };
    [first, second]
}

// Keep nearby cards in the same row or column when one changes size.
// Unrelated cards keep their manually chosen positions.
pub fn resize_pair(pos: &mut [Pos; 2], old: [Size; 2], sizes: [Size; 2], screen: (i32, i32)) {
    for vertical in [false, true] {
        let axis = |p: Pos| if vertical { p.y } else { p.x };
        let cross = |p: Pos| if vertical { p.x } else { p.y };
        let extent = |s: Size| if vertical { s.height() } else { s.width() };
        let a = usize::from(axis(pos[0]) > axis(pos[1]));
        let b = 1 - a;
        let gap = axis(pos[b]) - axis(pos[a]) - extent(old[a]);
        if (cross(pos[a]) - cross(pos[b])).abs() > SNAP || !(-8..=48).contains(&gap) {
            continue;
        }
        let limit = if vertical { screen.1 } else { screen.0 };
        let space = limit - extent(sizes[a]) - extent(sizes[b]);
        if space < 0 {
            *pos = layout(screen, sizes);
            return;
        }
        let gap = GAP.min(space);
        let start = axis(pos[a]).min(space - gap);
        let end = start + extent(sizes[a]) + gap;
        let common = cross(pos[a]).max(cross(pos[b]));
        if vertical {
            pos[a] = Pos {
                x: common,
                y: start,
            };
            pos[b] = Pos { x: common, y: end };
        } else {
            pos[a] = Pos {
                x: start,
                y: common,
            };
            pos[b] = Pos { x: end, y: common };
        }
        return;
    }
}

const SNAP: i32 = 12;
const GAP: i32 = 16;
fn nearest(value: i32, extent: i32, start: i32, other: i32, limit: i32) -> i32 {
    let end = start + other;
    [
        start,
        end - extent,
        start + (other - extent) / 2,
        start - GAP - extent,
        end + GAP,
    ]
    .into_iter()
    .filter(|&p| p >= 0 && p + extent <= limit && p.abs_diff(value) <= SNAP as u32)
    .min_by_key(|p| p.abs_diff(value))
    .unwrap_or(value)
}

pub fn snap(p: Pos, size: Size, other: Pos, reference: Size, screen: (i32, i32)) -> Pos {
    Pos {
        x: nearest(p.x, size.width(), other.x, reference.width(), screen.0),
        y: nearest(p.y, size.height(), other.y, reference.height(), screen.1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proportions_and_alignment() {
        let screen = (1600, 1000);
        let anchor = Pos { x: 100, y: 80 };
        for size in Size::ALL {
            assert_eq!(size.width() * 5, size.height() * 6);
            let right = anchor.x + size.width() + GAP;
            let below = anchor.y + size.height() + GAP;
            assert_eq!(
                snap(
                    Pos {
                        x: right - 7,
                        y: 90
                    },
                    size,
                    anchor,
                    size,
                    screen
                ),
                Pos { x: right, y: 80 }
            );
            assert_eq!(
                snap(
                    Pos {
                        x: 94,
                        y: below + 9
                    },
                    size,
                    anchor,
                    size,
                    screen
                ),
                Pos { x: 100, y: below }
            );
            let away = Pos {
                x: right + 13,
                y: 94,
            };
            assert_eq!(snap(away, size, anchor, size, screen), away);
        }
    }
    #[test]
    fn mixed_sizes_align_centers_and_far_edges() {
        let reference = Pos { x: 100, y: 80 };
        let align = |x| {
            snap(
                Pos { x, y: 540 },
                Size::Small,
                reference,
                Size::ExtraLarge,
                (1600, 1000),
            )
            .x
        };
        assert_eq!(align(235), 232);
        assert_eq!(align(360), 364);
    }
    #[test]
    fn resizing_preserves_row_and_gap() {
        let mut pos = [Pos { x: 479, y: 60 }, Pos { x: 50, y: 59 }];
        resize_pair(
            &mut pos,
            [Size::Medium; 2],
            [Size::Large, Size::ExtraLarge],
            (1560, 960),
        );
        assert_eq!(pos[0].y, pos[1].y);
        assert_eq!(pos[0].x - pos[1].x, Size::ExtraLarge.width() + GAP);
    }
}
