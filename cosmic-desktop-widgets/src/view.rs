use super::{
    App, Msg, Size,
    kind::{KINDS, Kind},
    monitor::Shape,
    weather::RefreshState,
};
use chrono::{Datelike, Days, NaiveDate};
use cosmic::{
    Element,
    iced::{
        self, Alignment, Border, Color, Length::Fill, Rectangle, mouse, widget::canvas, window::Id,
    },
    theme,
    widget::{self as w, button, icon, text},
};
const WEEK: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Remove(usize),
    Shape(usize, Shape),
    Resize(usize, Size),
}
impl w::menu::action::MenuAction for Menu {
    type Message = Msg;
    fn message(&self) -> Msg {
        match *self {
            Self::Shape(i, shape) => Msg::Shape(i, shape),
            Self::Remove(i) => Msg::Remove(i),
            Self::Resize(i, size) => Msg::Resize(i, size),
        }
    }
}
// Use the same two accents for paired readings. Keep the glass and numbers neutral.
pub fn blue(dark: bool) -> Color {
    if dark {
        Color::from_rgb8(126, 211, 255)
    } else {
        Color::from_rgb8(0, 68, 127)
    }
}
pub fn jade(dark: bool) -> Color {
    if dark {
        Color::from_rgb8(115, 231, 203)
    } else {
        Color::from_rgb8(0, 73, 63)
    }
}
// Battery, playback and microphone follow the same order as the gauges.
pub fn device_accents(dark: bool) -> [Color; 3] {
    let violet = if dark {
        Color::from_rgb8(207, 191, 255)
    } else {
        Color::from_rgb8(82, 49, 135)
    };
    [jade(dark), blue(dark), violet]
}

pub fn warning(dark: bool) -> Color {
    if dark {
        Color::from_rgb8(255, 161, 148)
    } else {
        Color::from_rgb8(132, 25, 25)
    }
}
// The smaller calendar text needs a darker shade on light glass.
fn jade_text(dark: bool) -> Color {
    if dark {
        Color::from_rgb8(146, 246, 221)
    } else {
        Color::from_rgb8(0, 49, 44)
    }
}
fn on_jade(dark: bool) -> Color {
    if dark { Color::BLACK } else { Color::WHITE }
}
pub fn glass(theme: &cosmic::Theme) -> (Color, Color) {
    // Color-coded gauges and small weekend dates need a little more backing
    // than ordinary text. Raise opacity only as far as the active palette needs.
    let (mut base, rim) = crate::glass::colors(theme, true);
    let dark = theme.cosmic().is_dark;
    let [battery, audio, mic] = device_accents(dark);
    while base.a < 1.
        && (crate::glass::contrast(jade_text(dark), base, dark) < 4.5
            || [battery, audio, mic, warning(dark)]
                .iter()
                .any(|&c| crate::glass::contrast(c, base, dark) < 3.))
    {
        base.a = (base.a + 0.02).min(1.);
    }
    (base, rim)
}
pub fn card(app: &App, id: Id) -> Element<'_, Msg> {
    let index = app
        .ids
        .iter()
        .position(|&s| s == id)
        .unwrap_or(crate::island::INDEX);
    let kind = KINDS[index];
    let size = app.sizes[index];
    let scale = size.scale();
    let content: Element<'_, Msg> = match kind {
        Kind::Island if id == app.island_handle => w::Space::new().width(Fill).height(Fill).into(),
        Kind::Island => crate::island::card(app),
        Kind::Weather => weather(app, scale),
        Kind::Calendar => calendar(app, scale),
        Kind::Status => w::canvas(app.status).width(Fill).height(Fill).into(),
        Kind::Monitor => w::canvas(app.monitor).width(Fill).height(Fill).into(),
    };
    let padding = if kind == Kind::Status {
        [12., 12.]
    } else {
        [16. * scale, 20. * scale]
    };
    let card: Element<'_, Msg> = if kind.shaped(size) || kind == Kind::Island {
        content
    } else {
        w::container(content)
            .padding(padding)
            .width(Fill)
            .height(Fill)
            .class(theme::Container::custom(move |theme| {
                crate::glass::style(theme, [size.radius() as f32; 4], glass(theme))
            }))
            .into()
    };
    use w::menu::Item;
    let mut entries = Vec::new();
    if kind.sizes().len() > 1 {
        let choices = kind
            .sizes()
            .iter()
            .copied()
            .map(|option| {
                Item::CheckBox(
                    format!(
                        "{}    {} × {}",
                        option.label(),
                        option.width(),
                        option.height()
                    ),
                    None,
                    option == size,
                    Menu::Resize(index, option),
                )
            })
            .collect();
        entries.push(Item::Folder(format!("尺寸 · {}", size.label()), choices));
    }
    if kind.shaped(size) {
        let choices = Shape::ALL
            .into_iter()
            .map(|shape| {
                Item::CheckBox(
                    shape.label().to_string(),
                    None,
                    app.monitor.shape == shape,
                    Menu::Shape(index, shape),
                )
            })
            .collect();
        entries.push(Item::Folder(
            format!("外形 · {}", app.monitor.shape.label()),
            choices,
        ));
    }
    if !entries.is_empty() {
        entries.push(Item::Divider)
    }
    entries.push(Item::Button(
        "删除小组件".to_string(),
        Some(icon::from_name("edit-delete-symbolic").into()),
        Menu::Remove(index),
    ));
    let items = w::menu::items(&Default::default(), entries);
    w::context_menu(card, Some(items))
        .window_id(id)
        .on_surface_action(Msg::Surface)
        .into()
}
fn symbol(name: &str, size: u16) -> w::Icon {
    let icon: w::Icon = icon::from_name(format!("weather-{name}-symbolic"))
        .size(size)
        .into();
    icon.class(theme::Svg::custom(|theme| iced::widget::svg::Style {
        color: Some(blue(theme.cosmic().is_dark)),
    }))
}

fn weather_date(date: NaiveDate) -> String {
    format!(
        "{}月{}日 星期{}",
        date.month(),
        date.day(),
        WEEK[date.weekday().num_days_from_monday() as usize]
    )
}

// Request local redraws only while this icon is mounted. Sending a message on
// every frame would rebuild all four desktop cards.
struct SpinningRefresh {
    start: std::time::Instant,
    icon: icon::Handle,
}

impl canvas::Program<Msg, cosmic::Theme> for SpinningRefresh {
    type State = ();

    fn update(
        &self,
        _: &mut (),
        event: &iced::Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        if let iced::Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            return Some(canvas::Action::request_redraw_at(
                *now + std::time::Duration::from_millis(33),
            ));
        }
        None
    }

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        theme: &cosmic::Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let angle = self.start.elapsed().as_secs_f32() * std::f32::consts::TAU;
        let rect = Rectangle::with_size(bounds.size());
        match &self.icon.data {
            icon::Data::Svg(handle) => frame.draw_svg(
                rect,
                iced::core::Svg::new(handle.clone())
                    .color(blue(theme.cosmic().is_dark))
                    .rotation(angle),
            ),
            icon::Data::Image(handle) => {
                frame.draw_image(rect, iced::core::Image::new(handle.clone()).rotation(angle))
            }
        }
        vec![frame.into_geometry()]
    }
}

fn refresh_button(state: RefreshState) -> Element<'static, Msg> {
    let refresh = icon::from_name("view-refresh-symbolic").size(16);
    let padding = theme::spacing().space_xxs;
    match state {
        RefreshState::Idle => button::icon(refresh).on_press(Msg::Refresh).into(),
        RefreshState::Loading(start) => {
            let spin = SpinningRefresh {
                start,
                icon: refresh.handle(),
            };
            button::custom(w::canvas(spin).width(16).height(16))
                .padding(padding)
                .class(theme::Button::Icon)
                .on_press(Msg::Refresh)
                .into()
        }
        RefreshState::Failed => {
            let alert = icon::from_name("dialog-warning-symbolic")
                .size(16)
                .icon()
                .class(theme::Svg::custom(|theme| iced::widget::svg::Style {
                    color: Some(warning(theme.cosmic().is_dark)),
                }));
            button::custom(alert)
                .padding(padding)
                .class(theme::Button::Icon)
                .on_press(Msg::Refresh)
                .into()
        }
    }
}

fn weather(app: &App, s: f32) -> Element<'_, Msg> {
    let today = app
        .saved
        .as_ref()
        .and_then(|s| s.weather.as_ref())
        .map_or(app.today, |f| f.today(chrono::Local::now()));
    let date = weather_date(today);
    let name = app
        .saved
        .as_ref()
        .and_then(|s| s.city["name"].as_str())
        .unwrap_or("天气");
    let header = w::row([])
        .align_y(Alignment::Center)
        .spacing(10. * s)
        .push(
            text(name)
                .size(22. * s)
                .font(cosmic::font::bold())
                .ellipsize(iced::core::text::Ellipsize::End(
                    iced::core::text::EllipsizeHeightLimit::Lines(1),
                ))
                .width(Fill),
        )
        .push(text(date).size((14. * s).max(10.)))
        .push(refresh_button(app.refresh_state));
    let body = w::column([])
        .spacing(if s < 0.8 { 3. } else { 9. * s })
        .push(header);
    let Some(saved) = &app.saved else {
        return body
            .push(w::container(text("请先在顶栏「COSMIC Weather」中选择城市")).center(Fill))
            .into();
    };
    let Some(f) = &saved.weather else {
        return body
            .push(w::container(text("—°").size(48. * s)).center(Fill))
            .into();
    };
    let find = |date: NaiveDate| {
        let label = date.format("%m-%d").to_string();
        f.days.iter().find(|d| d.date == label)
    };
    let mut current = w::column([])
        .spacing(3. * s)
        .push(text(&f.desc).size(23. * s).font(cosmic::font::bold()));
    if let Some(day) = find(today) {
        current = current
            .push(text(format!("最高 {}°   最低 {}°", day.high, day.low)).size((14. * s).max(10.)))
    }
    let conditions = w::row([])
        .align_y(Alignment::Center)
        .spacing(16. * s)
        .push(symbol(&f.icon, (52. * s).round() as u16))
        .push(text(format!("{}°", f.temp)).size(48. * s))
        .push(current);
    let mut forecast = w::row([]).spacing(2. * s);
    for i in 1..=5 {
        let date = today + Days::new(i);
        let label = if i == 1 {
            "明天".to_string()
        } else {
            format!("周{}", WEEK[date.weekday().num_days_from_monday() as usize])
        };
        let mut cell = w::column([])
            .align_x(Alignment::Center)
            .spacing(4. * s)
            .width(Fill)
            .push(text(label).size((14. * s).max(10.)));
        if let Some(d) = find(date) {
            cell = cell
                .push(symbol(&d.icon, (26. * s).round() as u16))
                .push(text(&d.desc).size((13. * s).max(10.)))
                .push(text(format!("{}°/{}°", d.high, d.low)).size((13. * s).max(10.)));
        } else {
            cell = cell.push(text("—"))
        }
        forecast = forecast.push(cell);
    }
    body.push(conditions)
        .push(text(&f.metrics).size((14. * s).max(10.)))
        .push(w::divider::horizontal::light())
        .push(w::container(forecast).width(Fill).center_y(Fill))
        .into()
}
fn first_cell(month: NaiveDate) -> NaiveDate {
    month - Days::new(month.weekday().num_days_from_monday() as u64)
}
fn calendar(app: &App, s: f32) -> Element<'_, Msg> {
    let month = app.month;
    let header = w::row([])
        .align_y(Alignment::Center)
        .spacing(4. * s)
        .push(
            text(format!("{}年{}月", month.year(), month.month()))
                .font(cosmic::font::semibold())
                .class(theme::Text::Custom(|theme| iced::widget::text::Style {
                    color: Some(jade_text(theme.cosmic().is_dark)),
                    ..Default::default()
                }))
                .size(if s < 0.8 { 15. } else { 27. * s })
                .width(Fill),
        )
        .push(button::icon(icon::from_name("go-previous-symbolic")).on_press(Msg::Month(-1)))
        .push(button::text("今天").on_press(Msg::Month(0)))
        .push(button::icon(icon::from_name("go-next-symbolic")).on_press(Msg::Month(1)));
    let mut weekdays = w::row([]);
    for label in WEEK {
        weekdays = weekdays.push(
            w::container(
                text(label)
                    .size((13. * s).max(10.))
                    .font(cosmic::font::semibold()),
            )
            .center_x(Fill),
        )
    }
    let mut body = w::column([])
        .spacing(if s < 0.8 { 2. } else { 5. * s })
        .push(header)
        .push(weekdays)
        .push(w::divider::horizontal::light());
    let start = first_cell(month);
    for week in 0..6 {
        let mut row = w::row([]);
        for col in 0..7 {
            let date = start + Days::new(week * 7 + col);
            let today = date == app.today;
            let adjacent = date.month() != month.month();
            let day = w::container(text(date.day().to_string()).size((15. * s).max(11.)))
                .center(if s < 0.8 { 19. } else { 32. * s })
                .class(theme::Container::custom(move |theme| {
                    let t = theme.cosmic();
                    let color = if today {
                        on_jade(t.is_dark)
                    } else if col >= 5 && !adjacent {
                        jade_text(t.is_dark)
                    } else {
                        t.on_bg_color().into()
                    };
                    iced::widget::container::Style {
                        text_color: Some(Color {
                            a: if adjacent && !today { 0.60 } else { 1. },
                            ..color
                        }),
                        background: today.then(|| jade(t.is_dark).into()),
                        border: Border {
                            radius: (16. * s).into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }));
            row = row.push(w::container(day).center_x(Fill));
        }
        body = body.push(w::container(row).center_y(Fill))
    }
    body.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_header_only_shows_month_day_and_weekday() {
        assert_eq!(
            weather_date(NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()),
            "12月30日 星期三"
        );
        assert_eq!(
            weather_date(NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()),
            "1月3日 星期日"
        );
    }

    #[test]
    fn accents_contrast_with_glass_and_today_has_a_legible_number() {
        use cosmic::Theme;
        let luminance = |c: Color| {
            let [r, g, b, _] = c.into_linear();
            r * 0.2126 + g * 0.7152 + b * 0.0722
        };
        let contrast = |a, b| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let low_opacity = |theme: Theme| {
            let mut palette = theme.cosmic().clone();
            palette.alpha_map = palette.alpha_map.offset(-0.25);
            Theme::custom(palette.into())
        };
        for theme in [
            low_opacity(Theme::light()),
            low_opacity(Theme::dark()),
            Theme::light(),
            Theme::dark(),
            Theme::light_hc(),
            Theme::dark_hc(),
        ] {
            let dark = theme.cosmic().is_dark;
            let [battery, playback, mic] = device_accents(dark);
            assert_eq!(battery, jade(dark));
            assert_eq!(playback, blue(dark));
            assert!(battery != playback && mic != playback && mic != battery);
            let (base, _) = glass(&theme);
            // Test the least favorable wallpaper for each theme.
            let behind = if dark { 1. } else { 0. };
            let blend = |v| base.a * v + (1. - base.a) * behind;
            let bg = Color::from_rgb(blend(base.r), blend(base.g), blend(base.b));
            for (color, min) in [
                (blue(dark), 3.),
                (mic, 3.),
                (warning(dark), 3.),
                (jade(dark), 3.),
                (jade_text(dark), 4.5),
                (theme.cosmic().on_bg_color().into(), 4.5),
            ] {
                let ratio = contrast(color, bg);
                assert!(ratio >= min, "{color:?} on {bg:?}: {ratio}");
            }
            assert!(contrast(on_jade(dark), jade(dark)) >= 4.5);
        }
    }

    #[test]
    fn six_weeks_cover_leap_day_and_year_boundaries() {
        for year in 2024..=2028 {
            for month in 1..=12 {
                let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
                let start = first_cell(first);
                assert_eq!(start.weekday(), chrono::Weekday::Mon);
                assert!((0..7).contains(&(first - start).num_days()));
                assert!(start + Days::new(42) >= first + chrono::Months::new(1));
            }
        }
    }
}
