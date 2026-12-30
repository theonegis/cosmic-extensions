use super::{
    App, Msg, Size,
    kind::{KINDS, Kind},
    monitor::Shape,
};
use chrono::{Datelike, Days, NaiveDate};
use cosmic::{
    Element,
    iced::{self, Alignment, Border, Color, Length::Fill, window::Id},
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
pub fn glass(theme: &cosmic::Theme) -> (Color, Color) {
    let t = theme.cosmic();
    (
        Color {
            a: 0.72,
            ..t.bg_color().into()
        },
        Color {
            a: 0.15,
            ..t.on_bg_color().into()
        },
    )
}
pub fn card(app: &App, id: Id) -> Element<'_, Msg> {
    let index = app.ids.iter().position(|&s| s == id).unwrap();
    let kind = KINDS[index];
    let size = app.sizes[index];
    let scale = size.scale();
    let content: Element<'_, Msg> = match kind {
        Kind::Weather => weather(app, scale),
        Kind::Calendar => calendar(app, scale),
        Kind::Status => w::canvas(app.status.values).width(Fill).height(Fill).into(),
        Kind::Monitor => w::canvas(app.monitor).width(Fill).height(Fill).into(),
    };
    let padding = if kind == Kind::Status {
        [12., 12.]
    } else {
        [16. * scale, 20. * scale]
    };
    let card: Element<'_, Msg> = if kind.shaped(size) {
        content
    } else {
        w::container(content)
            .padding(padding)
            .width(Fill)
            .height(Fill)
            .class(theme::Container::custom(move |theme| {
                let (base, rim) = glass(theme);
                iced::widget::container::Style {
                    background: Some(base.into()),
                    border: Border {
                        width: 1.,
                        radius: (size.radius() as f32).into(),
                        color: rim,
                    },
                    ..Default::default()
                }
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
    icon::from_name(format!("weather-{name}-symbolic"))
        .size(size)
        .into()
}

fn weather(app: &App, s: f32) -> Element<'_, Msg> {
    let today = app
        .saved
        .as_ref()
        .and_then(|s| s.weather.as_ref())
        .map_or(app.today, |f| f.today(chrono::Local::now()));
    let date = format!(
        "{}月{}日  星期{}",
        today.month(),
        today.day(),
        WEEK[today.weekday().num_days_from_monday() as usize]
    );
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
        .push(button::icon(icon::from_name("view-refresh-symbolic")).on_press(Msg::Refresh));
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
            .push(w::container(text(app.error.as_deref().unwrap_or("正在获取天气…"))).center(Fill))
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
    let state = if app.busy {
        "更新中"
    } else {
        app.error.as_deref().unwrap_or("当地时间")
    };
    body.push(conditions)
        .push(text(&f.metrics).size((14. * s).max(10.)))
        .push(w::divider::horizontal::light())
        .push(forecast)
        .push(w::Space::new().height(Fill))
        .push(text(format!("{state}  {}", f.stamp)).size((12. * s).max(10.)))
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
                        t.on_accent_color()
                    } else if col >= 5 && !adjacent {
                        t.accent_text_color()
                    } else {
                        t.on_bg_color()
                    };
                    iced::widget::container::Style {
                        text_color: Some(Color {
                            a: if adjacent && !today { 0.42 } else { 1. },
                            ..color.into()
                        }),
                        background: today.then(|| Color::from(t.accent_color()).into()),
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
