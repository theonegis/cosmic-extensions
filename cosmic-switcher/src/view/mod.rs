// SPDX-License-Identifier: GPL-3.0-only
use crate::{App, Mode, Msg, Session, Window};
use cosmic::{Element, iced, widget};
use iced::core::text::{Ellipsize, EllipsizeHeightLimit};
#[cfg(not(feature = "no-subsurfaces"))]
use iced::platform_specific::shell::subsurface_widget::Subsurface;
use iced::widget::{column, row};
use iced::{Alignment, Border, Length, Rectangle};

const RADIUS: f32 = 20.;

// Wayland blur regions are unions of integer rectangles in surface coordinates.
pub(super) fn frost_region(bounds: Rectangle) -> Vec<Rectangle> {
    let x = bounds.x.round();
    let y = bounds.y.round();
    let width = bounds.width.round();
    let height = bounds.height.round();
    let r = RADIUS.min(width / 2.).min(height / 2.).floor();
    let mut rects = Vec::with_capacity(2 * r as usize + 1);
    if height > 2. * r {
        rects.push(Rectangle {
            x,
            y: y + r,
            width,
            height: height - 2. * r,
        });
    }
    for i in 0..r as i32 {
        let dy = r - i as f32 - 0.5;
        let inset = (r - (r * r - dy * dy).sqrt()).round();
        for line in [y + i as f32, y + height - 1. - i as f32] {
            rects.push(Rectangle {
                x: x + inset,
                y: line,
                width: width - 2. * inset,
                height: 1.,
            });
        }
    }
    rects
}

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
    let opacity = s.panel_opacity.unwrap_or(1.0);
    let panel = widget::container(content)
        .padding(16)
        .class(cosmic::theme::Container::custom(move |theme| {
            iced::widget::container::Style {
                background: Some(
                    iced::Color {
                        a: opacity,
                        ..iced::Color::from(theme.cosmic().background(false).base)
                    }
                    .into(),
                ),
                border: Border {
                    radius: RADIUS.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }));
    let panel: Element<'_, Msg> = match &s.tracker {
        Some(tracker) => tracker.container((), panel).into(),
        None => panel.into(),
    };
    widget::container(panel)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}

#[test]
fn frost_stays_within_rounded_panel() {
    let panel = Rectangle {
        x: 140.,
        y: 100.,
        width: 680.,
        height: 160.,
    };
    let region = frost_region(panel);
    assert!(region.iter().all(|r| r.x >= panel.x
        && r.y >= panel.y
        && r.x + r.width <= panel.x + panel.width
        && r.y + r.height <= panel.y + panel.height));
    let inside = |x, y| region.iter().any(|r| r.contains(iced::Point::new(x, y)));
    assert!(inside(480., 100.) && inside(140., 160.));
    assert!(!inside(140., 100.) && !inside(819., 259.));
}
