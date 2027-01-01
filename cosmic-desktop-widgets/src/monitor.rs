use crate::{Msg, refresh};
use cosmic::{
    Theme,
    iced::{
        self, Color, Point, Radians, Rectangle, Renderer, Size, alignment, mouse,
        widget::canvas::{self, Frame, LineCap, Path, Stroke, Text, path::Arc},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    f32::consts::{PI, TAU},
    fs,
    time::Duration,
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Bloom,
    Clover,
    Cushion,
    Disc,
}

// Draw all shapes and their Wayland masks in a common design coordinate system.
const DESIGN_WIDTH: f32 = 336.;
fn scaled(p: Point) -> Point {
    let s = crate::Size::Small.width() as f32 / DESIGN_WIDTH;
    Point::new(p.x * s, p.y * s)
}
const CENTERS: [Point; 2] = [Point::new(89., 89.), Point::new(247., 191.)];

impl Shape {
    pub const ALL: [Self; 4] = [Self::Bloom, Self::Clover, Self::Cushion, Self::Disc];
    pub fn label(self) -> &'static str {
        match self {
            Self::Bloom => "花瓣",
            Self::Clover => "四叶草",
            Self::Cushion => "方糖",
            Self::Disc => "圆盘",
        }
    }
    fn outline(self, c: Point) -> Vec<Point> {
        (0..360)
            .map(|i| {
                let a = i as f32 * PI / 180.;
                let (y, x) = a.sin_cos();
                let r = match self {
                    Self::Bloom => 83. + 5. * (12. * (a - 0.04)).cos(),
                    Self::Clover => 84. - 11. * (4. * a).cos(),
                    Self::Cushion => 76. / (x.powi(4) + y.powi(4)).powf(0.25),
                    Self::Disc => 87.,
                };
                Point::new(c.x + x * r, c.y + y * r)
            })
            .collect()
    }
    // Rasterize the same outline used for drawing into Wayland input regions.
    // The transparent areas stay available to desktop icons.
    pub fn input(self) -> Vec<Rectangle> {
        let mut spans = Vec::new();
        for center in CENTERS {
            let points = self
                .outline(center)
                .into_iter()
                .map(scaled)
                .collect::<Vec<_>>();
            for row in 0..crate::Size::Small.height() {
                let y = row as f32 + 0.5;
                let mut xs = Vec::new();
                for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                    if (a.y > y) != (b.y > y) {
                        xs.push(a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
                    }
                }
                xs.sort_by(f32::total_cmp);
                for pair in xs.as_chunks::<2>().0 {
                    spans.push(Rectangle {
                        x: pair[0].floor(),
                        y: row as f32,
                        width: pair[1].ceil() - pair[0].floor(),
                        height: 1.,
                    });
                }
            }
        }
        spans
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Usage {
    pub cpu: Option<u8>,
    pub ram: Option<u8>,
    pub cpu_celsius: Option<i32>,
    pub ram_bytes: Option<u64>,
}
#[derive(Clone, Copy, Default)]
pub struct Monitor {
    pub usage: Usage,
    pub shape: Shape,
}
pub fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    let mut fields = stat.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    // guest and guest_nice are already included in user and nice.
    let mut times = [0u64; 8];
    for t in &mut times {
        *t = fields.next()?.parse().ok()?
    }
    Some((times.iter().sum(), times[3] + times[4]))
}
fn percent(total: u64, free: u64) -> Option<u8> {
    (total > 0).then(|| (100. * total.saturating_sub(free) as f64 / total as f64).round() as u8)
}
fn memory(info: &str) -> Option<(u8, u64)> {
    let field = |key: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    let total = field("MemTotal:")?;
    let available = field("MemAvailable:")?;
    Some((
        percent(total, available)?,
        total.saturating_sub(available).checked_mul(1024)?,
    ))
}

fn sensor_priority(chip: &str, label: &str) -> Option<u8> {
    match (chip, label) {
        ("coretemp", label) if label.starts_with("Package id ") => Some(0),
        ("k10temp" | "zenpower", "Tdie") => Some(0),
        ("k10temp" | "zenpower", "Tctl") => Some(1),
        ("coretemp", label) if label.starts_with("Core ") => Some(1),
        _ => None,
    }
}
fn cpu_sensors() -> Vec<(u8, std::path::PathBuf)> {
    let mut sensors = Vec::new();
    let Ok(chips) = fs::read_dir("/sys/class/hwmon") else {
        return sensors;
    };
    for chip in chips.flatten() {
        let root = chip.path();
        let Ok(name) = fs::read_to_string(root.join("name")) else {
            continue;
        };
        if !matches!(name.trim(), "coretemp" | "k10temp" | "zenpower") {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let filename = entry.file_name();
            let Some(prefix) = filename
                .to_str()
                .and_then(|s| s.strip_suffix("_label"))
                .filter(|s| s.starts_with("temp"))
            else {
                continue;
            };
            let Ok(label) = fs::read_to_string(entry.path()) else {
                continue;
            };
            if let Some(priority) = sensor_priority(name.trim(), label.trim()) {
                sensors.push((priority, root.join(format!("{prefix}_input"))));
            }
        }
    }
    sensors.sort_by_key(|s| s.0);
    sensors
}
fn temperature(sensors: &[(u8, std::path::PathBuf)]) -> Option<i32> {
    // Prefer the hottest package. Only read individual cores if needed.
    let mut best = None;
    for (priority, path) in sensors {
        if *priority > 0 && best.is_some() {
            break;
        }
        if let Some(raw) = fs::read_to_string(path)
            .ok()
            .and_then(|s| s.trim().parse::<i32>().ok())
            .filter(|v| (-40000..=150000).contains(v))
        {
            best = Some(raw.max(best.unwrap_or(raw)));
        }
    }
    best.map(|v| (v as f32 / 1000.).round() as i32)
}
pub fn watch() -> impl iced::futures::Stream<Item = Usage> {
    let mut previous = None;
    let mut sensors = None;
    refresh::samples(Duration::from_secs(2), move || {
        let now = fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|s| cpu_times(&s));
        let cpu = now.zip(previous).and_then(|((t, idle), (prev, old))| {
            percent(t.checked_sub(prev)?, idle.saturating_sub(old))
        });
        previous = now;
        let ram = fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| memory(&s));
        Usage {
            cpu,
            ram: ram.map(|v| v.0),
            ram_bytes: ram.map(|v| v.1),
            cpu_celsius: temperature(sensors.get_or_insert_with(cpu_sensors)),
        }
    })
}

fn stroke(color: Color, width: f32) -> Stroke<'static> {
    Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_cap(LineCap::Round)
}
fn chip(f: &mut Frame, c: Point, cpu: bool, ink: Color) {
    let p = |x, y| Point::new(c.x + x, c.y + y - 24.);
    let outline = Path::new(|b| {
        if cpu {
            b.rounded_rectangle(p(-10., -10.), Size::new(20., 20.), 4.into());
            b.rounded_rectangle(p(-4., -4.), Size::new(8., 8.), 1.into());
            for v in [-6., 0., 6.] {
                for side in [-1., 1.] {
                    b.move_to(p(v, side * 11.));
                    b.line_to(p(v, side * 14.));
                    b.move_to(p(side * 11., v));
                    b.line_to(p(side * 14., v));
                }
            }
        } else {
            b.rounded_rectangle(p(-16., -9.), Size::new(32., 18.), 3.into());
            b.move_to(p(-16., 4.));
            b.line_to(p(16., 4.));
            for x in [-9., -3., 3., 9.] {
                b.move_to(p(x, -4.));
                b.line_to(p(x, -1.));
                b.move_to(p(x, 8.));
                b.line_to(p(x, 11.));
            }
        }
    });
    f.stroke(&outline, stroke(ink, 2.4));
}
impl canvas::Program<Msg, Theme> for Monitor {
    type State = refresh::Layer<(Usage, Shape, Color, Color, Color, bool, iced::Font)>;
    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let (base, rim) = crate::view::glass(theme);
        let ink = theme.cosmic().on_bg_color().into();
        let dark = theme.cosmic().is_dark;
        let key = (
            self.usage,
            self.shape,
            base,
            rim,
            ink,
            dark,
            cosmic::font::bold(),
        );
        vec![
            state.draw(key, renderer, Rectangle::with_size(bounds.size()), |f| {
                f.scale(bounds.width / DESIGN_WIDTH);
                self.paint(f, base, rim, ink, dark);
            }),
        ]
    }
}
impl Monitor {
    fn paint(&self, f: &mut Frame, base: Color, rim: Color, ink: Color, dark: bool) {
        for (i, c) in CENTERS.into_iter().enumerate() {
            let (value, label, accent) = if i == 0 {
                (self.usage.cpu, "CPU", crate::view::jade(dark))
            } else {
                (self.usage.ram, "RAM", crate::view::blue(dark))
            };
            let points = self.shape.outline(c);
            let path = Path::new(|b| {
                b.move_to(points[0]);
                for p in &points[1..] {
                    b.line_to(*p)
                }
                b.close()
            });
            f.fill(&path, base);
            f.stroke(&path, stroke(rim, 1.));
            let start = PI * 0.67;
            let sweep = TAU - PI * 0.34;
            let arc = |amount: f32| {
                Path::new(|b| {
                    b.arc(Arc {
                        center: c,
                        radius: 62.,
                        start_angle: Radians(start),
                        end_angle: Radians(start + sweep * amount),
                    })
                })
            };
            f.stroke(&arc(1.), stroke(Color { a: 0.16, ..accent }, 10.));
            if let Some(n) = value
                && n > 0
            {
                let ratio = n as f32 / 100.;
                f.stroke(&arc(ratio), stroke(accent, 10.));
                let a = start + sweep * ratio;
                f.fill(
                    &Path::circle(Point::new(c.x + 62. * a.cos(), c.y + 62. * a.sin()), 2.3),
                    base,
                );
            }
            chip(f, c, i == 0, accent);
            for (content, offset, size) in [
                (
                    value.map_or_else(|| "—".into(), |n| format!("{n}%")),
                    12.,
                    34.,
                ),
                (label.into(), 55., 14.),
            ] {
                f.fill_text(Text {
                    content,
                    position: Point::new(c.x, c.y + offset),
                    size: iced::Pixels(size),
                    color: ink,
                    font: cosmic::font::bold(),
                    align_x: iced::core::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    ..Default::default()
                });
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters() {
        assert_eq!(
            cpu_times("cpu  10 2 5 70 5 1 5 2 5 2\ncpu0 0"),
            Some((100, 75))
        );
        assert_eq!(percent(100, 75), Some(25));
        assert_eq!(percent(0, 0), None);
        assert_eq!(
            memory("MemTotal: 200 kB\nMemFree: 10 kB\nMemAvailable: 70 kB"),
            Some((65, 130 * 1024))
        );
        assert_eq!(memory("MemTotal: 0"), None);
    }
    #[test]
    fn prefer_cpu_package_over_cores_and_ignore_unrelated_sensors() {
        assert_eq!(sensor_priority("coretemp", "Package id 0"), Some(0));
        assert_eq!(sensor_priority("coretemp", "Core 0"), Some(1));
        assert_eq!(sensor_priority("k10temp", "Tdie"), Some(0));
        assert_eq!(sensor_priority("nvme", "Composite"), None);
        assert_eq!(temperature(&[]), None);
    }
    #[test]
    fn transparent_corners() {
        for shape in Shape::ALL {
            let mask = shape.input();
            for center in CENTERS {
                assert!(mask.iter().any(|r| r.contains(scaled(center))))
            }
            for point in [Point::new(20., 250.), Point::new(300., 20.)] {
                assert!(!mask.iter().any(|r| r.contains(scaled(point))))
            }
        }
    }
}
