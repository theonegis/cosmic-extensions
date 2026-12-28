// SPDX-License-Identifier: GPL-3.0-only
use crate::{App, Mode, Msg, Session, Window};
use cosmic::{Element, iced, widget};
use iced::core::text::{Ellipsize, EllipsizeHeightLimit};
#[cfg(not(feature = "no-subsurfaces"))]
use iced::platform_specific::shell::subsurface_widget::Subsurface;
use iced::widget::{column, row};
use iced::{Alignment, Border, Length};

fn icon(app: &App, w: &Window, size: u16) -> Element<'static, Msg> {
    match app
        .icons
        .get(&w.info.app_id)
        .and_then(|info| info.icon.as_ref())
        .filter(|p| !p.as_os_str().is_empty())
    {
        Some(path) => widget::icon(widget::icon::from_path(path.clone()))
            .size(size)
            .into(),
        None => widget::icon::from_name("application-x-executable")
            .size(size)
            .into(),
    }
}

fn preview(app: &App, w: &Window) -> Element<'static, Msg> {
    let Some(img) = &w.image else {
        return icon(app, w, 48);
    };
    #[cfg(feature = "no-subsurfaces")]
    {
        widget::Image::new(img.image.clone()).into()
    }
    #[cfg(not(feature = "no-subsurfaces"))]
    {
        Subsurface::new(img.wl_buffer.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced::ContentFit::Contain)
            .transform(img.transform)
            .into()
    }
}

fn tile(app: &App, w: &Window, mode: Mode, selected: bool) -> Element<'static, Msg> {
    let content: Element<'static, Msg> = match mode {
        Mode::Apps => icon(app, w, 76),
        Mode::Windows => {
            let body = widget::container(preview(app, w))
                .center_x(Length::Fixed(264.))
                .center_y(Length::Fixed(148.));
            let label = row![
                icon(app, w, 20),
                widget::text::caption(w.info.title.clone())
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fixed(264.));
            column![body, label].spacing(8).into()
        }
    };
    let button = widget::button::custom(content)
        .padding(10)
        .class(cosmic::theme::Button::Text)
        .on_press(Msg::Select(w.handle.clone()));
    widget::container(button)
        .class(cosmic::theme::Container::custom(move |theme| {
            let mut style = iced::widget::container::Style::default();
            if selected {
                let color: iced::Color = theme.cosmic().accent_color().into();
                style.border = Border {
                    radius: 12.0.into(),
                    color,
                    width: 2.,
                };
                style.background = Some(iced::Color { a: 0.13, ..color }.into());
            }
            style
        }))
        .into()
}

pub fn strip<'a>(app: &'a App, s: &Session) -> Element<'a, Msg> {
    let find = |i: usize| app.windows.iter().find(|w| w.handle == s.order[i]);
    let tiles = s
        .page()
        .filter_map(|i| find(i).map(|w| tile(app, w, s.mode, i == s.selected)));
    let label = find(s.selected)
        .map(|w| {
            if s.mode == Mode::Apps && !w.info.app_id.is_empty() {
                app.icons
                    .get(&w.info.app_id)
                    .map(|info| info.name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| w.info.app_id.clone())
            } else {
                w.info.title.clone()
            }
        })
        .unwrap_or_default();
    let caption = widget::text::body(format!(
        "{}    {} / {}",
        label,
        s.selected + 1,
        s.order.len()
    ))
    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
    let content = column![row(tiles).spacing(12).align_y(Alignment::Center), caption]
        .spacing(12)
        .align_x(Alignment::Center);
    let panel = widget::container(content)
        .padding(16)
        .class(cosmic::theme::Container::custom(|theme| {
            iced::widget::container::Style {
                background: Some(
                    iced::Color::from(theme.cosmic().background(theme.transparent).base).into(),
                ),
                border: Border {
                    radius: 20.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }));
    widget::container(panel)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}
