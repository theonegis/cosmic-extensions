use super::{Action, Island, Tab, data};
use crate::{
    App, Msg,
    status::audio::{Level, Route},
    view::{blue, glass, jade},
};
use chrono::{Datelike, Local, Timelike};
use cosmic::{
    Element, Theme,
    iced::{
        self, Alignment, Color,
        Length::Fill,
        Point, Rectangle, Size,
        widget::canvas::{self, Frame, LineCap, Path, Stroke},
    },
    theme,
    widget::{self as w, button, icon, text},
};
type El = Element<'static, Msg>;
fn msg(a: Action) -> Msg {
    Msg::Island(a)
}
fn line(s: impl Into<String>, size: f32) -> El {
    text(s.into())
        .size(size)
        .width(Fill)
        .ellipsize(iced::core::text::Ellipsize::End(
            iced::core::text::EllipsizeHeightLimit::Lines(1),
        ))
        .into()
}
fn symbol(name: &'static str, size: u16) -> w::Icon {
    icon::from_name(name).size(size).into()
}
fn gap() -> w::Space {
    w::Space::new().width(Fill)
}
// The system's ordinary button radius can be smaller than a capsule end.
// Keep theme colors, including hover, focus, high contrast and disabled states.
fn capsule(primary: bool) -> theme::Button {
    use button::Catalog;
    let class = move || {
        if primary {
            theme::Button::Suggested
        } else {
            theme::Button::Text
        }
    };
    let round = move |mut style: button::Style| {
        style.border_radius = (if primary { 26. } else { 19. }).into();
        style
    };
    theme::Button::Custom {
        active: Box::new(move |f, t| round(t.active(f, false, &class()))),
        hovered: Box::new(move |f, t| round(t.hovered(f, false, &class()))),
        pressed: Box::new(move |f, t| round(t.pressed(f, false, &class()))),
        disabled: Box::new(move |t| round(t.disabled(&class()))),
    }
}
fn tile(content: impl Into<El>) -> El {
    w::container(content)
        .width(Fill)
        .padding([10, 14])
        .class(theme::Container::custom(|theme| {
            let mut color: Color = theme.cosmic().bg_color().into();
            color.a = if theme.cosmic().is_dark { 0.34 } else { 0.33 };
            iced::widget::container::Style {
                background: Some(color.into()),
                border: iced::Border::default().rounded(16),
                ..Default::default()
            }
        }))
        .into()
}
enum Paint {
    Clock(u32, u32),
    Marker(f32),
    Gauge(f32, bool),
    Wave(bool),
}
impl canvas::Program<Msg, Theme> for Paint {
    type State = std::sync::OnceLock<std::time::Instant>;
    // Animate only the media surface. Sending a global tick would redraw every widget.
    fn update(
        &self,
        _: &mut Self::State,
        event: &iced::Event,
        _: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        if let (Self::Wave(true), iced::Event::Window(iced::window::Event::RedrawRequested(now))) =
            (self, event)
        {
            return Some(canvas::Action::request_redraw_at(
                *now + std::time::Duration::from_millis(50),
            ));
        }
        None
    }
    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        b: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let t = theme.cosmic();
        let mut f = Frame::new(renderer, b.size());
        let accent: Color = t.accent_color().into();
        let ink: Color = t.on_bg_color().into();
        let (w, h) = (b.width, b.height);
        let mid = Point::new(w / 2., h / 2.);
        let stroke = |color, width| {
            Stroke::default()
                .with_line_cap(LineCap::Round)
                .with_color(color)
                .with_width(width)
        };
        let round = |x, y, w, h| {
            Path::new(|p| p.rounded_rectangle(Point::new(x, y), Size::new(w, h), (h * 0.5).into()))
        };
        match *self {
            Paint::Clock(hour, min) => {
                let dial = Path::circle(mid, 14.);
                f.fill(&dial, Color { a: 0.18, ..accent });
                f.stroke(&dial, stroke(ink, 1.5));
                let at = |n: f32, r: f32| {
                    let (sin, cos) = (n * std::f32::consts::TAU).sin_cos();
                    Point::new(mid.x + r * sin, mid.y - r * cos)
                };
                for k in 0..12 {
                    f.fill(
                        &Path::circle(at(k as f32 / 12., 11.), if k % 3 == 0 { 1.1 } else { 0.55 }),
                        ink,
                    )
                }
                f.stroke(
                    &Path::line(mid, at((hour as f32 + min as f32 / 60.) / 12., 6.)),
                    stroke(ink, 2.5),
                );
                f.stroke(&Path::line(mid, at(min as f32 / 60., 9.)), stroke(ink, 1.5));
                f.fill(&Path::circle(mid, 1.8), accent)
            }
            Paint::Marker(index) => {
                let step = w / 4.;
                f.fill(&round(0., 0., w, h), Color { a: 0.085, ..ink });
                let x = (step * index).clamp(0., w - step);
                let pill = round(x + 3., 3., step - 6., h - 6.);
                f.fill(&pill, Color::from(t.bg_color()));
                f.fill(&pill, Color { a: 0.19, ..accent });
                f.stroke(&pill, stroke(Color { a: 0.55, ..accent }, 1.))
            }
            Paint::Gauge(value, cpu) => {
                f.fill(&round(0., 0., w, h), Color { a: 0.11, ..ink });
                if value > 0. {
                    f.fill(
                        &round(0., 0., (w * value).max(h), h),
                        if cpu {
                            jade(t.is_dark)
                        } else {
                            blue(t.is_dark)
                        },
                    )
                }
            }
            Paint::Wave(on) => {
                let phase = state
                    .get_or_init(std::time::Instant::now)
                    .elapsed()
                    .as_secs_f32()
                    * 6.;
                let bars = if w < 60. { 5 } else { 23 };
                let half = (bars / 2) as f32;
                for k in 0..bars {
                    let d = (k as f32 - half) / half;
                    let amp = if on {
                        (phase * 2. + k as f32 * 1.75).sin().abs()
                    } else {
                        0.20
                    };
                    let y = 2. + (1. - d * d) * (0.25 + amp) * h * 0.34;
                    let x = (k as f32 + 0.5) * w / bars as f32;
                    f.stroke(
                        &Path::line(Point::new(x, h / 2. - y), Point::new(x, h / 2. + y)),
                        stroke(
                            if k <= bars / 2 {
                                jade(t.is_dark)
                            } else {
                                blue(t.is_dark)
                            },
                            3.5,
                        ),
                    )
                }
            }
        }
        vec![f.into_geometry()]
    }
}
// Center a fixed strip so controls stay under the pointer throughout expansion.
const STRIP: i32 = 246;
const GAP: i32 = 6;
const KEYS: [(usize, i32, &str); 2] = [
    (1, 34, "media-playback-pause-symbolic"),
    (2, 28, "media-skip-forward-symbolic"),
];
fn mini(i: &Island) -> Option<&data::Media> {
    if i.tab == Tab::Media && i.expand.value > 0.97 {
        return None;
    }
    i.players.iter().find(|m| m.playing)
}
pub fn control_at(i: &Island, point: Point) -> Option<Action> {
    let player = mini(i)?;
    if (point.y - super::SMALL.1 as f32 / 2.).abs() > 19. {
        return None;
    }
    let mut right = (i.dims().0 + STRIP) / 2;
    for (n, size, _) in KEYS.into_iter().rev() {
        if !player.controls[n] {
            continue;
        }
        if ((right - size) as f32..right as f32).contains(&point.x) {
            return Some(Action::Control(player.bus.clone(), n));
        }
        right -= size + GAP;
    }
    None
}
fn cover(i: &Island, player: &data::Media, size: u16) -> Option<El> {
    let (key, handle) = i.cover.as_ref()?;
    if *key != player.art {
        return None;
    }
    Some(
        iced::widget::image(handle.clone()?)
            .width(size)
            .height(size)
            .border_radius(f32::from(size) * 0.21)
            .into(),
    )
}
fn strip(i: &Island, player: &data::Media) -> El {
    let mut labels = w::column([]).width(Fill).push(line(&player.title, 14.));
    if !player.artist.is_empty() {
        labels = labels.push(line(&player.artist, 12.));
    }
    let mut row = w::row([])
        .align_y(Alignment::Center)
        .spacing(GAP as u16)
        .width(STRIP as u16)
        .push(
            cover(i, player, 36)
                .unwrap_or_else(|| w::canvas(Paint::Wave(true)).width(36).height(26).into()),
        )
        .push(labels);
    for (n, size, glyph) in KEYS {
        if player.controls[n] {
            row = row.push(
                button::custom(w::container(symbol(glyph, 16)).center(size as u16))
                    .padding(0)
                    .class(capsule(n == 1))
                    .on_press(msg(Action::Control(player.bus.clone(), n))),
            );
        }
    }
    w::container(row).center(Fill).into()
}
fn header(i: &Island) -> El {
    if let Some(p) = mini(i) {
        return strip(i, p);
    }
    let now = Local::now();
    let weekday =
        ["一", "二", "三", "四", "五", "六", "日"][now.weekday().num_days_from_monday() as usize];
    let date = format!("{}月{}日  周{}", now.month(), now.day(), weekday);
    let clock = w::row([])
        .align_y(Alignment::Center)
        .spacing(8)
        .push(
            w::canvas(Paint::Clock(now.hour(), now.minute()))
                .width(32)
                .height(32),
        )
        .push(
            text(now.format("%H:%M").to_string())
                .size(23)
                .font(cosmic::font::bold()),
        )
        .push(gap())
        .push(text(date).size(14));
    w::container(clock)
        .padding([0, 18])
        .width(Fill)
        .center_y(Fill)
        .into()
}
// The compositor blurs the backdrop. Draw the diagonal reflections below
// the content, with a separate inset highlight that never touches the text.
fn aero(theme: &Theme, sheen: f32) -> iced::widget::container::Style {
    let (mut base, rim) = glass(theme);
    let mut style = crate::glass::style(theme, [super::RADIUS as f32; 4], (base, rim));
    if base.a >= 1. {
        return style;
    }
    let t = theme.cosmic();
    let ink = t.on_bg_color().into();
    let accent: Color = t.accent_color().into();
    base.a = (base.a + sheen).min(1.);
    let reflect = |strength: f32| {
        // Keep the readability floor of the shared glass surface, including
        // for custom dark palettes over bright wallpaper.
        let mut k = strength;
        while k > 0.001 {
            let channel = |b: f32, c: f32| b + (0.86 + 0.14 * c - b) * k;
            let tint = Color::from_rgba(
                channel(base.r, accent.r),
                channel(base.g, accent.g),
                channel(base.b, accent.b),
                (base.a + 0.45 * k).min(1.),
            );
            if crate::glass::contrast(ink, tint, t.is_dark) >= 4.5 {
                return tint;
            }
            k *= 0.5;
        }
        base
    };
    let glint = if t.is_dark { 0.14 } else { 0.42 };
    let mut gradient = iced::gradient::Linear::new(2.12);
    for (offset, intensity) in [
        (0., 0.82),
        (0.21, 0.25),
        (0.215, 1.),
        (0.35, 0.52),
        (0.355, 0.02),
        (0.68, 0.),
        (0.69, 0.46),
        (1., 0.08),
    ] {
        gradient = gradient.add_stop(offset, reflect(intensity * glint));
    }
    style.background = Some(gradient.into());
    style.border.color = Color {
        a: 0.28,
        ..Color::BLACK
    };
    style
}
fn bevel(theme: &Theme) -> iced::widget::container::Style {
    if theme.cosmic().is_high_contrast {
        return Default::default();
    }
    let shine = Color {
        a: if theme.cosmic().is_dark { 0.32 } else { 0.68 },
        ..Color::WHITE
    };
    iced::widget::container::Style {
        border: iced::Border::default()
            .color(shine)
            .width(1.)
            .rounded(super::RADIUS as f32 - 1.),
        ..Default::default()
    }
}
pub fn card(app: &App) -> El {
    let i = &app.island;
    let header = w::container(header(i))
        .width(Fill)
        .height(super::SMALL.1 as u16);
    let mut content = w::column([]).push(header);
    if i.expand.value > 0.12 {
        let mut tabs = w::row([]).width(Fill);
        for (tab, title, glyph) in [
            (Tab::Device, "设备", "computer-symbolic"),
            (Tab::Media, "播放", "media-playback-start-symbolic"),
            (Tab::Clips, "剪贴板", "edit-paste-symbolic"),
            (Tab::Apps, "应用", "view-grid-symbolic"),
        ] {
            let mut label = text(title).size(14);
            if i.tab == tab {
                label = label.font(cosmic::font::bold())
            }
            tabs = tabs.push(
                button::custom(
                    w::container(
                        w::row([])
                            .align_y(Alignment::Center)
                            .spacing(6)
                            .push(symbol(glyph, 16))
                            .push(label),
                    )
                    .center(Fill),
                )
                .padding(0)
                .width(Fill)
                .height(38)
                .class(capsule(false))
                .on_press(msg(Action::Choose(tab))),
            )
        }
        let strip = iced::widget::stack![
            w::canvas(Paint::Marker(i.marker.value))
                .height(38)
                .width(Fill),
            tabs
        ]
        .height(38);
        let body = match i.tab {
            Tab::Device => device(app),
            Tab::Media => media(i),
            Tab::Apps => apps(i),
            Tab::Clips => clips(i),
        };
        content = content.push(
            w::column([])
                .padding([0, 16])
                .spacing(12)
                .push(strip)
                .push(body),
        );
    }
    // Tint the entire layer during a tab change. Also invalidates old canvas
    // pixels on renderers that track partial damage between different tabs.
    let sheen = i.marker.start.map_or(0., |t| {
        ((t.elapsed().as_secs_f32() / 0.245).min(1.) * std::f32::consts::PI).sin() * 0.055
    });
    let (width, height) = i.dims();
    let pad = super::padding((width, height));
    let inner = w::container(w::Space::new().width(Fill).height(Fill))
        .class(theme::Container::custom(bevel));
    let edge = w::container(inner).padding(1).width(Fill).height(Fill);
    let panel = w::container(iced::widget::stack![edge, content].width(Fill).height(Fill))
        .width(width as u16)
        .height(height as u16)
        .clip(true)
        .class(theme::Container::custom(move |theme| aero(theme, sheen)));
    iced::widget::pin(panel)
        .x(pad.left as f32)
        .y(pad.top as f32)
        .into()
}
fn device(app: &App) -> El {
    let usage = app.monitor.usage;
    let gauge = |name: &str, n: Option<u8>, cpu: bool| {
        let value = n.map(|v| format!("{v}%")).unwrap_or("—".into());
        tile(
            w::column([])
                .spacing(7)
                .push(
                    w::row([])
                        .align_y(Alignment::Center)
                        .push(text(name.to_owned()).size(14).font(cosmic::font::bold()))
                        .push(gap())
                        .push(text(value).size(18).font(cosmic::font::bold())),
                )
                .push(
                    w::canvas(Paint::Gauge(f32::from(n.unwrap_or(0)) / 100., cpu))
                        .height(5)
                        .width(Fill),
                ),
        )
    };
    let device = |name, desc: &str, value: String| {
        w::row([])
            .align_y(Alignment::Center)
            .spacing(9)
            .push(symbol(name, 16))
            .push(text(desc.to_owned()).size(14))
            .push(gap())
            .push(text(value).size(14))
    };
    let volume = |v: Option<Level>, fallback: &str| {
        let desc = v.map(|l| l.route.label()).unwrap_or(fallback);
        let value = v
            .map(|l| {
                if l.muted {
                    "静音".into()
                } else {
                    format!("{}%", l.percent)
                }
            })
            .unwrap_or("—".into());
        let icon = match v.map(|l| l.route) {
            Some(Route::Bluetooth | Route::Headphones) => "audio-headphones-symbolic",
            _ if fallback == "麦克风" => "audio-input-microphone-symbolic",
            _ => "audio-volume-high-symbolic",
        };
        device(icon, desc, value)
    };
    let audio = app.status.audio;
    let bt = w::row([])
        .spacing(9)
        .align_y(Alignment::Center)
        .push(symbol("bluetooth-active-symbolic", 16))
        .push(text("蓝牙").size(14))
        .push(
            text(app.island.bt.clone().unwrap_or("—".into()))
                .width(Fill)
                .align_x(Alignment::End)
                .size(14)
                .ellipsize(iced::core::text::Ellipsize::End(
                    iced::core::text::EllipsizeHeightLimit::Lines(1),
                )),
        );
    let connection = tile(
        w::column([])
            .spacing(7)
            .push(volume(audio.output, "输出"))
            .push(volume(audio.input, "麦克风"))
            .push(bt),
    );
    let net = |label: &'static str, glyph, [down, up]: [String; 2]| {
        w::row([])
            .align_y(Alignment::Center)
            .spacing(9)
            .push(symbol(glyph, 16))
            .push(text(label).size(14).width(88))
            .push(
                text(format!("↓  {down}"))
                    .size(14)
                    .width(Fill)
                    .align_x(Alignment::End),
            )
            .push(
                text(format!("↑  {up}"))
                    .size(14)
                    .width(Fill)
                    .align_x(Alignment::End),
            )
    };
    let proxy = app
        .island
        .total
        .map(|v| v.map(data::bytes))
        .unwrap_or_else(|| ["—".into(), "—".into()]);
    w::column([])
        .spacing(9)
        .push(
            w::row([])
                .spacing(10)
                .push(gauge("CPU", usage.cpu, true))
                .push(gauge("RAM", usage.ram, false)),
        )
        .push(connection)
        .push(tile(
            w::column([])
                .spacing(6)
                .push(net(
                    "实时网速",
                    "network-wireless-symbolic",
                    app.status.stats.speeds(),
                ))
                .push(net("今日代理", "network-vpn-symbolic", proxy)),
        ))
        .into()
}
fn timestamp(us: i64) -> String {
    let t = us.max(0) / 1_000_000;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}
fn media(i: &Island) -> El {
    let current = i.players.first();
    let active = i.playing();
    let title = current.map_or("暂无播放内容", |p| &p.title);
    let artist = current.map_or("打开支持媒体控制的音乐或视频应用", |p| {
        &p.artist
    });
    let mut controls = w::row([]).align_y(Alignment::Center).spacing(22);
    for (n, icon) in [
        "media-skip-backward-symbolic",
        if active {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        },
        "media-skip-forward-symbolic",
    ]
    .into_iter()
    .enumerate()
    {
        let action = button::custom(symbol(icon, 22))
            .padding(if n == 1 { 15 } else { 10 })
            .class(capsule(n == 1));
        controls = controls.push(if let Some(p) = current.filter(|p| p.controls[n]) {
            action.on_press(msg(Action::Control(p.bus.clone(), n)))
        } else {
            action
        })
    }
    let mut track = w::row([]).align_y(Alignment::Center).spacing(14);
    if let Some(art) = current.and_then(|p| cover(i, p, 72)) {
        track = track.push(art);
    }
    let mut labels = w::column([]).width(Fill).spacing(3).push(line(title, 19.));
    if !artist.is_empty() {
        labels = labels.push(line(artist, 14.));
    }
    track = track
        .push(labels)
        .push(w::canvas(Paint::Wave(active)).width(32).height(28));
    let mut info = w::column([])
        .width(Fill)
        .align_x(Alignment::Center)
        .spacing(8)
        .push(w::container(track).center_y(72));
    let mut transport = w::row([]).align_y(Alignment::Center).width(Fill);
    if let Some(player) = current.filter(|p| p.length > 0) {
        let pos = i.scrub.as_ref().map(|(_, v)| *v).or_else(|| {
            player.elapsed(
                player
                    .sampled
                    .map_or(std::time::Duration::ZERO, |t| t.elapsed()),
            )
        });
        let fraction = pos.unwrap_or_default() as f64 / player.length as f64;
        let bar: El = if let Some(track) = player.seek.clone() {
            w::slider(
                0..=10000,
                (fraction * 10000.).round() as i32,
                move |value| msg(Action::Scrub(track.clone(), value)),
            )
            .on_release(msg(Action::Seek))
            .width(Fill)
            .into()
        } else {
            w::canvas(Paint::Gauge(fraction as f32, true))
                .width(Fill)
                .height(5)
                .into()
        };
        // A track change must also release the slider's pointer capture.
        let timeline = iced::widget::keyed_column([(i.slider_id, bar)]).width(Fill);
        info = info.push(w::container(timeline).center_y(22));
        let left = pos.map(timestamp).unwrap_or_else(|| "–:––".into());
        let right = pos
            .map(|v| format!("−{}", timestamp(player.length - v / 1_000_000 * 1_000_000)))
            .unwrap_or_else(|| timestamp(player.length));
        transport = transport
            .push(text(left).size(13).width(Fill))
            .push(controls)
            .push(text(right).size(13).width(Fill).align_x(Alignment::End));
    } else {
        transport = transport.push(gap()).push(controls).push(gap());
    }
    info = info.push(transport);
    if !i.feedback.is_empty() {
        info = info.push(text(i.feedback).size(13))
    } else if let Some(player) = current {
        let id = player
            .bus
            .trim_start_matches("org.mpris.MediaPlayer2.")
            .split('.')
            .next()
            .unwrap_or_default();
        if i.players.len() > 1 {
            info = info.push(
                button::text(format!("{id}   ·   切换播放器")).on_press(msg(Action::NextPlayer)),
            )
        } else {
            info = info.push(text(id.to_owned()).size(13))
        }
    }
    tile(w::container(info).center_y(212))
}
fn apps(i: &Island) -> El {
    let chart = |name: &'static str, items: Vec<(&str, String)>| {
        let mut col = w::column([])
            .spacing(4)
            .push(text(name).size(14).font(cosmic::font::bold()));
        for (n, (app, value)) in items.iter().enumerate() {
            let info = i.top.icons.get(*app);
            let label = info.map_or(*app, |info| info.name.as_str());
            let path = info.and_then(|info| info.icon.as_ref()).filter(|p| {
                !matches!(
                    p.file_stem().and_then(|s| s.to_str()),
                    Some("application-default" | "application-x-executable")
                )
            });
            let mark: El = if let Some(path) = path {
                icon::icon(icon::from_path(path.clone())).size(20).into()
            } else {
                let letter = label
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();
                w::container(text(letter).size(12).font(cosmic::font::bold()))
                    .center(20)
                    .class(theme::Container::custom(|t| {
                        let tint: Color = t.cosmic().accent_color().into();
                        iced::widget::container::Style {
                            background: Some(Color { a: 0.24, ..tint }.into()),
                            border: iced::Border::default().rounded(6),
                            ..Default::default()
                        }
                    }))
                    .into()
            };
            col = col.push(
                w::row([])
                    .spacing(9)
                    .align_y(Alignment::Center)
                    .push(text(format!("{}", n + 1)).size(13).width(12))
                    .push(mark)
                    .push(line(label, 14.))
                    .push(text(value.clone()).size(14).font(cosmic::font::bold())),
            )
        }
        if items.is_empty() {
            col = col.push(text("正在采样…").size(14))
        }
        tile(w::container(col).height(92))
    };
    w::column([])
        .spacing(8)
        .push(chart(
            "CPU 占用前三",
            i.top
                .cpu
                .iter()
                .map(|(s, n)| (s.as_str(), format!("{n:.1}%")))
                .collect(),
        ))
        .push(chart(
            "内存占用前三",
            i.top
                .ram
                .iter()
                .map(|(s, n)| (s.as_str(), data::bytes(*n)))
                .collect(),
        ))
        .into()
}
fn clips(i: &Island) -> El {
    if !i.recording {
        let label = if i.feedback.is_empty() {
            "仅在内存保留 20 条，关闭记录后清空。\n请避免复制未标记的密码等敏感信息。"
        } else {
            i.feedback
        };
        let onboarding = w::column([])
            .spacing(13)
            .align_x(Alignment::Center)
            .width(Fill)
            .padding(12)
            .push(symbol("edit-paste-symbolic", 28))
            .push(text("文本、图片与文件引用").font(cosmic::font::bold()))
            .push(text(label).size(14).align_x(Alignment::Center))
            .push(button::suggested("开启记录").on_press(msg(Action::Record)));
        return tile(w::container(onboarding).center_y(212));
    }
    let header = w::row([])
        .align_y(Alignment::Center)
        .push(text(format!("{} / 20   {}", i.history.len(), i.feedback)).size(13))
        .push(gap())
        .push(button::text("清空").on_press(msg(Action::Clear)))
        .push(button::text("关闭记录").on_press(msg(Action::Record)));
    let mut list = w::column([]).spacing(4);
    for (n, s) in i.history.iter().enumerate() {
        let mark: El = if let Some(handle) = &s.thumbnail {
            iced::widget::image(handle.clone())
                .width(24)
                .height(24)
                .into()
        } else {
            symbol(s.icon, 20).into()
        };
        let row = w::row([])
            .spacing(10)
            .align_y(Alignment::Center)
            .push(w::container(mark).center(24))
            .push(line(s.preview.clone(), 14.))
            .push(symbol("edit-copy-symbolic", 16));
        list = list.push(
            button::custom(row)
                .width(Fill)
                .padding([8, 6])
                .class(theme::Button::Text)
                .on_press(msg(Action::Copy(n))),
        )
    }
    if i.history.is_empty() {
        list = list.push(
            w::container(text("复制的内容会出现在这里").size(14))
                .center_x(Fill)
                .padding(22),
        )
    }
    tile(
        w::column([]).spacing(4).push(header).push(
            w::scrollable(w::container(list).padding([0, 8]).width(Fill))
                .width(Fill)
                .scrollbar_width(3.)
                .scroller_width(3.)
                .height(172),
        ),
    )
}

#[test]
fn durations_cover_long_videos() {
    assert_eq!(timestamp(0), "0:00");
    assert_eq!(timestamp(65_800_000), "1:05");
    assert_eq!(timestamp(3_605_000_000), "1:00:05");
}

#[test]
fn reflections_protect_text_and_disable_for_high_contrast() {
    use iced::{Background, Gradient};
    for theme in [
        Theme::light(),
        Theme::dark(),
        Theme::light_hc(),
        Theme::dark_hc(),
    ] {
        let t = theme.cosmic();
        match aero(&theme, 0.).background.unwrap() {
            Background::Gradient(Gradient::Linear(line)) => {
                assert!(!t.is_high_contrast);
                for stop in line.stops.iter().flatten() {
                    assert!(
                        crate::glass::contrast(t.on_bg_color().into(), stop.color, t.is_dark)
                            >= 4.5
                    );
                }
            }
            Background::Color(color) => {
                assert_eq!(color.a, 1.);
                assert_eq!(bevel(&theme).border.width, 0.);
            }
        }
    }
}
