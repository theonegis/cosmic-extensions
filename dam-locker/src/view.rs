// SPDX-License-Identifier: GPL-3.0-only
use super::{Locker, Msg, auth};
use chrono::{Datelike, Local};
use cosmic::{
    Element,
    iced::{
        self, Alignment, Color, ContentFit,
        Length::Fill,
        widget::{container, image::Handle},
    },
    theme, widget as w,
};
use std::{fs::File, io::Read, os::unix::fs::OpenOptionsExt, path::Path};
pub struct Visuals {
    name: String,
    avatar: Option<Handle>,
    wallpaper: Option<Handle>,
}
fn picture(path: &Path) -> Option<Handle> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let stat = file.metadata().ok()?;
    if !stat.is_file() || stat.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mut data = vec![];
    file.take(2 * 1024 * 1024).read_to_end(&mut data).ok()?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::Png)
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.into_rgba8();
    Some(Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}
fn label(value: String, size: f32) -> Element<'static, Msg> {
    w::text(value)
        .font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..cosmic::font::default()
        })
        .size(size)
        .class(theme::Text::from(Color::WHITE))
        .into()
}
fn glass(alpha: f32, r: f32) -> theme::Container<'static> {
    theme::Container::custom(move |_| container::Style {
        background: Some(Color::from_rgba(1., 1., 1., alpha).into()),
        border: iced::Border {
            color: Color::from_rgba(1., 1., 1., 0.35),
            width: 1.,
            radius: r.into(),
        },
        ..Default::default()
    })
}
impl Visuals {
    pub fn new(user: auth::User) -> Self {
        let avatar = user
            .login
            .to_str()
            .ok()
            .filter(|s| !s.contains('/'))
            .and_then(|s| picture(&Path::new("/var/lib/AccountsService/icons").join(s)));
        let wallpaper = picture(Path::new("/usr/local/lib/dam-greeter/wallpaper.jpg"));
        Self {
            name: user.name.chars().take(28).collect(),
            avatar,
            wallpaper,
        }
    }
    pub fn render(&self, app: &Locker) -> Element<'static, Msg> {
        let now = Local::now();
        let day = ["一", "二", "三", "四", "五", "六", "日"]
            [now.weekday().num_days_from_monday() as usize];
        let mut layout = w::column([])
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .push(w::Space::new().height(iced::Length::FillPortion(1)))
            .push(label(
                format!("{}月{}日  星期{}", now.month(), now.day(), day),
                21.,
            ))
            .push(label(now.format("%H:%M").to_string(), 104.))
            .push(w::Space::new().height(iced::Length::FillPortion(5)));
        if app.show {
            let avatar: Element<'static, Msg> = match &self.avatar {
                Some(h) => iced::widget::image(h.clone())
                    .width(72)
                    .height(72)
                    .content_fit(ContentFit::Cover)
                    .border_radius(36.)
                    .into(),
                None => w::container(label(self.name.chars().take(1).collect(), 32.))
                    .class(glass(0.18, 36.))
                    .center_x(72)
                    .center_y(72)
                    .into(),
            };
            let value = if app.busy {
                "正在验证…".to_string()
            } else if app.secret.is_empty() {
                "输入密码".to_string()
            } else {
                "•".repeat(app.secret.chars().count().min(14))
            };
            let field = w::row([])
                .align_y(Alignment::Center)
                .push(w::Space::new().width(10))
                .push(
                    w::text(value)
                        .size(15)
                        .class(theme::Text::from(Color::WHITE))
                        .width(Fill),
                )
                .push(
                    iced::widget::mouse_area(
                        w::container(label("→".into(), 19.))
                            .center_x(32)
                            .center_y(32)
                            .class(glass(0.18, 16.)),
                    )
                    .on_press(Msg::Submit)
                    .interaction(iced::mouse::Interaction::Pointer),
                );
            layout = layout
                .push(avatar)
                .push(w::Space::new().height(8))
                .push(label(self.name.clone(), 18.))
                .push(w::Space::new().height(12))
                .push(
                    w::container(field)
                        .padding(5)
                        .width(202)
                        .class(glass(0.23, 22.)),
                )
                .push(w::Space::new().height(8))
                .push(label(
                    if app.error {
                        "验证失败，请重试"
                    } else {
                        " "
                    }
                    .to_string(),
                    14.,
                ));
        } else {
            layout = layout.push(w::Space::new().height(188))
        }
        layout = layout.push(w::Space::new().height(iced::Length::FillPortion(1)));
        let bg: Element<'static, Msg> = if let Some(h) = self.wallpaper.clone() {
            iced::widget::image(h)
                .width(Fill)
                .height(Fill)
                .content_fit(ContentFit::Cover)
                .into()
        } else {
            w::Space::new().width(Fill).height(Fill).into()
        };
        let alpha = if self.wallpaper.is_some() { 0.32 } else { 1. };
        let front = w::container(layout)
            .width(Fill)
            .height(Fill)
            .class(theme::Container::custom(move |_| container::Style {
                background: Some(Color::from_rgba(0.025, 0.09, 0.14, alpha).into()),
                ..Default::default()
            }));
        iced::widget::stack![bg, front]
            .width(Fill)
            .height(Fill)
            .into()
    }
}
