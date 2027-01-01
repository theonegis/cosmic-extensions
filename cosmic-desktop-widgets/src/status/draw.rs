use super::{Battery, Readings, audio::Route};
use crate::{Msg, refresh::Layer};
use cosmic::{
    Theme,
    iced::{
        self, Color, Point, Radians, Rectangle, Renderer, Size, alignment, mouse,
        widget::canvas::{self, Frame, LineCap, Path, Stroke, Text, path::Arc},
    },
};
use std::f32::consts::{PI, TAU};

fn stroke(c: Color, w: f32) -> Stroke<'static> {
    Stroke::default()
        .with_color(c)
        .with_width(w)
        .with_line_cap(LineCap::Round)
}
fn caption(
    f: &mut Frame,
    at: Point,
    content: impl Into<String>,
    size: f32,
    color: Color,
    bold: bool,
) {
    f.fill_text(Text {
        content: content.into(),
        position: at,
        size: iced::Pixels(size),
        color,
        font: if bold {
            cosmic::font::bold()
        } else {
            cosmic::font::default()
        },
        align_x: iced::core::text::Alignment::Center,
        align_y: alignment::Vertical::Center,
        ..Default::default()
    });
}
fn icon(f: &mut Frame, at: Point, route: Option<Route>, color: Color, muted: bool, charge: bool) {
    let p = |x, y| Point::new(at.x + x, at.y + y);
    let shape = Path::new(|b| match route {
        None => {
            b.rounded_rectangle(p(-11., -6.), Size::new(19., 12.), 3.into());
            b.move_to(p(11., -2.));
            b.line_to(p(11., 2.));
            if charge {
                b.move_to(p(0., -3.5));
                b.line_to(p(-3., 0.5));
                b.line_to(p(0., 0.5));
                b.line_to(p(-2., 3.5));
            } else {
                for x in [-7., -3., 1.] {
                    b.move_to(p(x, -2.));
                    b.line_to(p(x, 2.));
                }
            }
        }
        Some(Route::Speaker) => {
            b.move_to(p(-10., -3.));
            for (x, y) in [(-6., -3.), (0., -8.), (0., 8.), (-6., 3.), (-10., 3.)] {
                b.line_to(p(x, y));
            }
            b.close();
            for r in [5., 9.] {
                b.arc(Arc {
                    center: p(0., 0.),
                    radius: r,
                    start_angle: Radians(-0.76),
                    end_angle: Radians(0.76),
                });
            }
        }
        Some(Route::Headphones | Route::Bluetooth | Route::HeadsetMic | Route::BluetoothMic) => {
            b.arc(Arc {
                center: p(0., 0.),
                radius: 9.,
                start_angle: Radians(PI),
                end_angle: Radians(TAU),
            });
            for x in [-9., 5.] {
                b.rounded_rectangle(p(x, 0.), Size::new(4., 7.), 1.5.into());
            }
            if matches!(route, Some(Route::HeadsetMic | Route::BluetoothMic)) {
                b.move_to(p(7., 7.));
                b.line_to(p(5., 10.));
                b.line_to(p(0., 10.));
            }
            if matches!(route, Some(Route::Bluetooth | Route::BluetoothMic)) {
                b.move_to(p(-2., -3.));
                for (x, y) in [(3., 2.), (0., 5.), (0., -5.), (3., -2.), (-2., 3.)] {
                    b.line_to(p(x, y));
                }
            }
        }
        Some(Route::InternalMic | Route::ExternalMic) => {
            b.rounded_rectangle(p(-3.5, -10.), Size::new(7., 12.), 3.5.into());
            b.arc(Arc {
                center: p(0., -1.),
                radius: 7.,
                start_angle: Radians(0.),
                end_angle: Radians(PI),
            });
            b.move_to(p(0., 6.));
            b.line_to(p(0., 10.));
            if route == Some(Route::ExternalMic) {
                b.move_to(p(-5., 10.));
                b.line_to(p(5., 10.));
                for y in [-6., -3.] {
                    b.move_to(p(-3., y));
                    b.line_to(p(-1., y));
                }
            }
        }
    });
    f.stroke(&shape, stroke(color, 1.85));
    if muted {
        f.stroke(&Path::line(p(-10., -10.), p(10., 10.)), stroke(color, 2.5));
    }
}
fn low_battery(battery: Battery) -> bool {
    battery.percent.is_some_and(|p| p <= 15) && !battery.charging && !battery.plugged
}

pub(super) fn speed_text(bytes: f32) -> String {
    let mut amount = bytes;
    let mut unit = "B/s";
    for next in ["KB/s", "MB/s", "GB/s", "TB/s"] {
        if amount < 1000. {
            break;
        }
        amount /= 1000.;
        unit = next;
    }
    if amount < 10. && unit != "B/s" {
        format!("{amount:.1} {unit}")
    } else {
        format!("{amount:.0} {unit}")
    }
}
type Style = (Color, bool, iced::Font, iced::Font);
#[derive(Default)]
pub struct Layers {
    gauges: Layer<(super::Battery, super::Audio, Style)>,
    network: Layer<(super::Network, Style)>,
}
impl canvas::Program<Msg, Theme> for Readings {
    type State = Layers;
    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let ink: Color = theme.cosmic().on_bg_color().into();
        let sub = Color { a: 0.9, ..ink };
        let dark = theme.cosmic().is_dark;
        let accents = crate::view::device_accents(dark);
        let style = (ink, dark, cosmic::font::default(), cosmic::font::bold());
        let canvas = Rectangle::with_size(bounds.size());
        let gauges = state.gauges.draw(
            (self.stats.battery, self.audio, style),
            renderer,
            canvas,
            |f| {
                f.scale(bounds.width / 240.);
                self.gauges(f, ink, sub, accents, crate::view::warning(dark));
            },
        );
        // Restrict per-second damage to the area below the horizontal rule.
        let split = (120. * bounds.width / 240.).min(bounds.height);
        let network = state.network.draw(
            (self.stats.network, style),
            renderer,
            Rectangle {
                y: split,
                height: bounds.height - split,
                ..canvas
            },
            |f| {
                f.scale(bounds.width / 240.);
                self.network(
                    f,
                    ink,
                    sub,
                    [crate::view::blue(dark), crate::view::jade(dark)],
                );
            },
        );
        vec![gauges, network]
    }
}
impl Readings {
    fn gauges(&self, f: &mut Frame, ink: Color, sub: Color, accents: [Color; 3], warning: Color) {
        let battery = self.stats.battery;
        let power = if battery.charging {
            "充电中"
        } else if battery.plugged {
            "已接电"
        } else {
            "电池"
        };
        for (i, level) in [None, self.audio.output, self.audio.input]
            .into_iter()
            .enumerate()
        {
            let x = 40. + 80. * i as f32;
            let c = Point::new(x, 32.);
            let percent = if i == 0 {
                battery.percent.map(u16::from)
            } else {
                level.map(|l| l.percent)
            };
            let muted = level.is_some_and(|l| l.muted);
            let color = if percent.is_none() {
                sub
            } else if muted || (i == 0 && low_battery(battery)) {
                warning
            } else {
                accents[i]
            };
            let route = level.map(|l| l.route).or(match i {
                1 => Some(Route::Speaker),
                2 => Some(Route::InternalMic),
                _ => None,
            });
            let label = level.map_or([power, "音量", "麦克风"][i], |l| l.route.label());
            f.stroke(
                &Path::circle(c, 25.),
                stroke(Color { a: 0.17, ..color }, 5.),
            );
            if let Some(v) = percent
                && v > 0
                && !muted
            {
                f.stroke(
                    &Path::new(|b| {
                        b.arc(Arc {
                            center: c,
                            radius: 25.,
                            start_angle: Radians(-PI / 2.),
                            end_angle: Radians(-PI / 2. + TAU * (v.min(100) as f32 / 100.)),
                        })
                    }),
                    stroke(color, 5.),
                );
            }
            icon(f, c, route, color, muted, battery.charging);
            let value = if muted {
                "静音".into()
            } else {
                percent.map_or_else(|| "—".into(), |v| format!("{v}%"))
            };
            caption(f, Point::new(x, 76.), value, 19., ink, true);
            caption(f, Point::new(x, 98.), label, 12.5, sub, false);
        }
        let divider = stroke(Color { a: 0.14, ..ink }, 1.);
        f.stroke(
            &Path::line(Point::new(6., 117.), Point::new(234., 117.)),
            divider,
        );
        f.stroke(
            &Path::line(Point::new(120., 133.), Point::new(120., 186.)),
            divider,
        );
    }
    fn network(&self, f: &mut Frame, ink: Color, sub: Color, accents: [Color; 2]) {
        for (i, label) in ["下载", "上传"].into_iter().enumerate() {
            let color = if self.stats.network.speed.is_some() {
                accents[i]
            } else {
                sub
            };
            let x = 60. + i as f32 * 120.;
            let dir: f32 = if i == 0 { 1. } else { -1. };
            let p = |dx, dy| Point::new(x - 16. + dx, 137. + dir * dy);
            f.stroke(
                &Path::new(|b| {
                    b.move_to(p(0., -6.));
                    b.line_to(p(0., 6.));
                    b.move_to(p(-4., 2.));
                    b.line_to(p(0., 6.));
                    b.line_to(p(4., 2.));
                }),
                stroke(color, 1.8),
            );
            caption(f, Point::new(x + 6., 137.), label, 13., sub, false);
            caption(
                f,
                Point::new(x, 160.),
                self.stats
                    .network
                    .speed
                    .map_or_else(|| "—".into(), |v| speed_text(v[i])),
                17.,
                ink,
                true,
            );
            let h = self.stats.network.history[i];
            let peak = h.iter().copied().fold(1024., f32::max);
            let line = Path::new(|b| {
                for (j, v) in h.iter().enumerate() {
                    let q = Point::new(x - 46. + j as f32 * 4., 190. - v / peak * 14.);
                    if j == 0 { b.move_to(q) } else { b.line_to(q) }
                }
            });
            f.stroke(&line, stroke(color, 1.8));
        }
    }
}
#[test]
fn units() {
    assert_eq!(speed_text(0.), "0 B/s");
    assert_eq!(speed_text(12800.), "13 KB/s");
    assert_eq!(speed_text(1_200_000.), "1.2 MB/s");
}

#[test]
fn low_battery_requires_a_known_level_and_no_external_power() {
    let low = Battery {
        percent: Some(15),
        ..Default::default()
    };
    assert!(low_battery(low));
    assert!(!low_battery(Battery {
        plugged: true,
        ..low
    }));
    assert!(!low_battery(Battery {
        charging: true,
        ..low
    }));
    assert!(!low_battery(Battery {
        percent: Some(16),
        ..low
    }));
    assert!(!low_battery(Battery::default()));
}
