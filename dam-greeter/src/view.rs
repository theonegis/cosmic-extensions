// SPDX-License-Identifier: GPL-3.0-only
use super::{
    avatar,
    theme::{Colors, style},
};
use chrono::{Datelike, Local};
use cosmic::{
    Element,
    iced::{
        self, Alignment, Border, Color, ContentFit, Font, Length::Fill, Shadow, Vector,
        widget as iw,
    },
    theme, widget as w,
};
use std::{path::Path, time::Duration};

pub fn minutes() -> impl iced::futures::Stream<Item = ()> {
    iced::futures::stream::unfold((), |_| async {
        let ms = 60_000 - Local::now().timestamp_millis().rem_euclid(60_000);
        tokio::time::sleep(Duration::from_millis(ms as u64)).await;
        Some(((), ()))
    })
}
pub struct Visuals {
    avatar: iw::image::Handle,
    wallpaper: Option<iw::image::Handle>,
    pub colors: Colors,
    frost: Option<crate::glass::Frost>,
}
fn font(weight: iced::font::Weight) -> Font {
    Font {
        weight,
        ..Font::with_name("OPPO Sans")
    }
}
pub fn text<'a, M: 'a>(s: impl Into<String>, size: f32, c: Color) -> Element<'a, M> {
    w::text(s.into())
        .size(size)
        .font(font(iced::font::Weight::Normal))
        .class(theme::Text::from(c))
        .into()
}
fn label<'a, M: 'a>(s: String, size: f32, height: f32) -> Element<'a, M> {
    let render = |c| {
        w::text(s.clone())
            .size(size)
            .font(font(if size <= 19. {
                iced::font::Weight::Medium
            } else {
                iced::font::Weight::Semibold
            }))
            .class(theme::Text::from(c))
    };
    iw::stack![
        w::container(render(Color::BLACK.scale_alpha(0.55)))
            .padding([2, 0])
            .center_y(height + 2.),
        w::container(render(Color::WHITE)).center_y(height)
    ]
    .into()
}

pub fn option<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    msg: Option<M>,
    colors: Colors,
    selected: bool,
) -> Element<'a, M> {
    if selected {
        return button(content, msg, colors, true);
    }
    iw::button(content)
        .padding(0)
        .class(theme::iced::Button::Custom(Box::new(move |_, status| {
            let alpha = match status {
                iw::button::Status::Pressed => crate::theme::PRESSED_ALPHA,
                iw::button::Status::Hovered => 0.06,
                _ => 0.,
            };
            iw::button::Style {
                background: Some(colors.ink.scale_alpha(alpha).into()),
                border_radius: 19.into(),
                border: Border {
                    radius: 19.into(),
                    ..Default::default()
                },
                text_color: colors.ink,
                ..Default::default()
            }
        })))
        .on_press_maybe(msg)
        .into()
}
pub fn button<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    msg: Option<M>,
    colors: Colors,
    accent: bool,
) -> Element<'a, M> {
    iw::button(content)
        .padding(0)
        .class(theme::iced::Button::Custom(Box::new(move |_, status| {
            let hover = matches!(
                status,
                iw::button::Status::Hovered | iw::button::Status::Pressed
            );
            let mut bg = if accent { colors.accent } else { colors.glass };
            if hover {
                bg.a = 1.;
            }
            iw::button::Style {
                background: Some(bg.into()),
                text_color: if accent { colors.mark } else { colors.ink },
                border: Border {
                    radius: 22.into(),
                    width: if hover && accent { 2. } else { 0. },
                    color: colors.mark.scale_alpha(0.35),
                },
                border_radius: 22.into(),
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.16),
                    offset: Vector::new(0., 3.),
                    blur_radius: 12.,
                },
                ..Default::default()
            }
        })))
        .on_press_maybe(msg)
        .into()
}
impl Visuals {
    pub fn new(base: &Path, user: &str) -> Self {
        let wallpaper = avatar::picture(&base.join("wallpaper.jpg"));
        Self {
            avatar: avatar::portrait(user),
            frost: wallpaper.as_ref().map(crate::glass::Frost::new),
            wallpaper: wallpaper.map(avatar::handle),
            colors: style(&base.join("palette")),
        }
    }
    pub fn popup<'a, M: 'a>(&'a self, content: Element<'a, M>) -> Element<'a, M> {
        crate::glass::Panel(self.frost.as_ref(), self.colors).behind(content)
    }
    pub fn account(&mut self, user: &str) {
        self.avatar = avatar::portrait(user);
    }
    pub fn field<'a, M: Clone + 'a>(
        &self,
        entry: Element<'a, M>,
        submit: Option<M>,
    ) -> Element<'a, M> {
        let c = self.colors;
        let arrow = button(
            w::container(text("→", 20., c.mark))
                .center_x(32)
                .center_y(32)
                .into(),
            submit,
            c,
            true,
        );
        let row = w::row([entry, arrow]).spacing(6).align_y(Alignment::Center);
        w::container(row)
            .width(270)
            .height(46)
            .padding([0, 8, 0, 19])
            .align_y(Alignment::Center)
            .class(theme::Container::custom(move |_| iw::container::Style {
                background: Some(c.glass.into()),
                border: Border {
                    radius: 24.into(),
                    width: 2.,
                    color: c.accent.scale_alpha(0.82),
                },
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.22),
                    offset: Vector::new(0., 4.),
                    blur_radius: 16.,
                },
                ..Default::default()
            }))
            .into()
    }
    pub fn scene<'a, M: Clone + 'a>(
        &self,
        name: &str,
        field: Option<Element<'a, M>>,
        notice: &str,
        footer: Option<Element<'a, M>>,
    ) -> Element<'a, M> {
        let now = Local::now();
        let day = ["一", "二", "三", "四", "五", "六", "日"]
            [now.weekday().num_days_from_monday() as usize];
        let time = w::column([
            label(
                format!("{}月{}日  星期{}", now.month(), now.day(), day),
                19.,
                24.,
            ),
            label(now.format("%H:%M").to_string(), 76., 92.),
        ])
        .align_x(Alignment::Center);
        let background: Element<'a, M> = match &self.wallpaper {
            Some(h) => iw::image(h.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(ContentFit::Cover)
                .into(),
            None => w::container(w::Space::new())
                .width(Fill)
                .height(Fill)
                .class(theme::Container::custom(|_| iw::container::Style {
                    background: Some(Color::from_rgb8(28, 66, 87).into()),
                    ..Default::default()
                }))
                .into(),
        };
        let shade = iced::gradient::Linear::new(std::f32::consts::PI)
            .add_stop(0., Color::BLACK.scale_alpha(0.24))
            .add_stop(0.48, Color::BLACK.scale_alpha(0.38))
            .add_stop(1., Color::BLACK.scale_alpha(0.46));
        let clock = w::container(time)
            .padding(iced::Padding::default().top(44))
            .center_x(Fill)
            .height(Fill)
            .class(theme::Container::custom(move |_| iw::container::Style {
                background: Some(shade.into()),
                ..Default::default()
            }));
        let mut stack = iw::stack![background, clock].width(Fill).height(Fill);
        if let Some(field) = field {
            let avatar = iw::stack![
                iw::image(self.avatar.clone())
                    .width(92)
                    .height(92)
                    .content_fit(ContentFit::Cover)
                    .border_radius(46.),
                w::container(w::Space::new())
                    .width(92)
                    .height(92)
                    .class(theme::Container::custom(|_| iw::container::Style {
                        border: Border {
                            width: 2.,
                            radius: 46.into(),
                            color: Color::WHITE.scale_alpha(0.75)
                        },
                        ..Default::default()
                    }))
            ];
            let center = w::column([])
                .align_x(Alignment::Center)
                .push(avatar)
                .push(w::Space::new().height(12))
                .push(label(name.chars().take(28).collect(), 24., 32.))
                .push(w::Space::new().height(9))
                .push(field)
                .push(w::Space::new().height(8))
                .push(label(notice.chars().take(76).collect(), 15., 22.))
                .height(220);
            stack = stack.push(
                w::container(center)
                    .padding(iced::Padding::default().top(94))
                    .center_x(Fill)
                    .center_y(Fill),
            );
        }
        if let Some(footer) = footer {
            stack = stack.push(footer)
        }
        stack.into()
    }
}
