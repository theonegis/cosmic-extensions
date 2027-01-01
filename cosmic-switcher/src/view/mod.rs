// SPDX-License-Identifier: GPL-3.0-only
use crate::{App, Mode, Msg, Session, Window};
use cosmic::cctk::wayland_client::protocol::wl_output::Transform;
use cosmic::{Element, iced, widget};
use iced::core::text::{Ellipsize, EllipsizeHeightLimit};
#[cfg(not(feature = "no-subsurfaces"))]
use iced::platform_specific::shell::subsurface_widget::Subsurface;
use iced::widget::{column, row};
use iced::{Alignment, Border, Length, Rectangle, Size};

#[cfg(not(feature = "no-subsurfaces"))]
mod scrolled;

const RADIUS: f32 = 20.;
pub(super) const PREVIEW_INSET: f32 = 8.;

// Wayland blur regions are unions of integer rectangles in surface coordinates.
pub(super) fn frost_region(bounds: Rectangle) -> Vec<Rectangle> {
    rounded_region(bounds, RADIUS)
}

pub(super) fn rounded_region(bounds: Rectangle, radius: f32) -> Vec<Rectangle> {
    let x = bounds.x.round();
    let y = bounds.y.round();
    let width = bounds.width.round();
    let height = bounds.height.round();
    let r = radius.min(width / 2.).min(height / 2.).floor();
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

pub(crate) fn icon(app: &App, w: &Window, size: u16) -> Element<'static, Msg> {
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

// The Wayland viewport uses the widget's layout bounds directly. With Fill
// on both axes, Contain alone still stretches the buffer to the entire tile.
pub(crate) fn preview_size(frame: Size, source: Size, transform: Transform) -> Size {
    let source = match transform {
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270 => {
            Size::new(source.height, source.width)
        }
        _ => source,
    };
    let inner = Size::new(
        frame.width - 2. * PREVIEW_INSET,
        frame.height - 2. * PREVIEW_INSET,
    );
    let fit = iced::ContentFit::Contain.fit(source, inner);
    // Wayland requires a positive integer destination, even for very thin windows.
    Size::new(fit.width.round().max(1.), fit.height.round().max(1.))
}

pub(crate) fn preview(app: &App, w: &Window, frame: Size) -> Element<'static, Msg> {
    let Some(img) = w.image.as_ref().filter(|i| i.width > 0 && i.height > 0) else {
        return icon(app, w, (frame.height - 2. * PREVIEW_INSET).min(48.) as u16);
    };
    render_image(img, frame, app.overview.is_some())
}
pub(crate) fn image(img: &crate::backend::CaptureImage, frame: Size) -> Element<'static, Msg> {
    render_image(img, frame, false)
}
fn render_image(
    img: &crate::backend::CaptureImage,
    frame: Size,
    _scrolling: bool,
) -> Element<'static, Msg> {
    let source = Size::new(img.width as f32, img.height as f32);
    #[cfg(feature = "no-subsurfaces")]
    {
        // This renderer displays the raw pixel buffer without a surface transform.
        let size = preview_size(frame, source, Transform::Normal);
        widget::Image::new(img.image.clone())
            .width(Length::Fixed(size.width))
            .height(Length::Fixed(size.height))
            .content_fit(iced::ContentFit::Contain)
            .into()
    }
    #[cfg(not(feature = "no-subsurfaces"))]
    {
        let size = preview_size(frame, source, img.transform);
        let surface = Subsurface::new(img.wl_buffer.clone())
            .width(Length::Fixed(size.width))
            .height(Length::Fixed(size.height))
            .transform(img.transform);
        if _scrolling {
            Element::new(scrolled::Scrolled(surface))
        } else {
            surface.into()
        }
    }
}

fn tile(app: &App, w: &Window, mode: Mode, selected: bool, width: u16) -> Element<'static, Msg> {
    let content: Element<'static, Msg> = match mode {
        Mode::Apps => icon(app, w, width),
        Mode::Windows => {
            let width = f32::from(width);
            let frame = Size::new(width, (width * 9. / 16.).round());
            let body = widget::container(preview(app, w, frame))
                .center_x(Length::Fixed(frame.width))
                .center_y(Length::Fixed(frame.height))
                .class(cosmic::theme::Container::custom(|theme| {
                    let neutral: iced::Color = theme.cosmic().background(false).on.into();
                    iced::widget::container::Style {
                        background: Some(iced::Color { a: 0.08, ..neutral }.into()),
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }));
            let label = row![
                icon(app, w, 20),
                widget::text::body(w.info.title.clone())
                    .width(Length::Fill)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fixed(width));
            column![label, body].spacing(8).into()
        }
    };
    let button = widget::button::custom(content)
        .padding(10)
        .class(cosmic::theme::Button::Text)
        .on_press(Msg::Select(w.handle.clone()));
    let tile = widget::container(button).class(cosmic::theme::Container::custom(move |theme| {
        let mut style = iced::widget::container::Style::default();
        if selected {
            let accent: iced::Color = theme.cosmic().accent_color().into();
            if mode == Mode::Apps {
                let neutral: iced::Color = theme.cosmic().background(false).on.into();
                style.border.radius = 18.0.into();
                style.background = Some(iced::Color { a: 0.17, ..neutral }.into());
            } else {
                style.border = Border {
                    radius: 12.0.into(),
                    color: accent,
                    width: 3.,
                };
                style.background = Some(iced::Color { a: 0.1, ..accent }.into());
            }
        }
        style
    }));
    if mode == Mode::Windows {
        return tile.into();
    }

    // Reserve one line below every icon so the strip never moves while cycling.
    let label = if selected {
        app.icons
            .get(&w.info.app_id)
            .map(|info| info.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(if w.info.app_id.is_empty() {
                &w.info.title
            } else {
                &w.info.app_id
            })
    } else {
        " "
    };
    let caption = widget::text::body(label.to_owned())
        .width(Length::Fixed(f32::from(width) + 20.))
        .align_x(Alignment::Center)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
    column![tile, caption]
        .align_x(Alignment::Center)
        .spacing(6)
        .into()
}

pub fn strip<'a>(app: &'a App, s: &Session) -> Element<'a, Msg> {
    let layout = s.layout();
    let page = s.page();
    let rows = (page.start..page.end).step_by(layout.columns).map(|start| {
        let tiles = (start..(start + layout.columns).min(page.end)).filter_map(|i| {
            let w = app.windows.iter().find(|w| w.handle == s.order[i])?;
            Some(tile(app, w, s.mode, i == s.selected, layout.tile_width))
        });
        row(tiles).spacing(12).align_y(Alignment::Center).into()
    });
    let content = iced::widget::column(rows)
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
fn preview_fills_one_inner_axis_and_preserves_the_other() {
    let frame = Size::new(352., 198.);
    for (w, h, width, height) in [
        (2560., 1080., 336., 142.),
        (1920., 1080., 324., 182.),
        (800., 600., 243., 182.),
        (1080., 1920., 102., 182.),
        (64., 64., 182., 182.),
        (1., 5000., 1., 182.),
    ] {
        assert_eq!(
            preview_size(frame, Size::new(w, h), Transform::Normal),
            Size::new(width, height)
        );
    }
}

#[test]
fn preview_uses_displayed_orientation() {
    let frame = Size::new(240., 135.);
    let source = Size::new(800., 400.);
    for transform in [
        Transform::_90,
        Transform::_270,
        Transform::Flipped90,
        Transform::Flipped270,
    ] {
        assert_eq!(preview_size(frame, source, transform), Size::new(60., 119.));
    }
    assert_eq!(
        preview_size(frame, source, Transform::_180),
        Size::new(224., 112.)
    );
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
