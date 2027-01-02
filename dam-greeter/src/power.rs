// SPDX-License-Identifier: GPL-3.0-only
//! Shared controls. Ask login1 as the current account, without elevation or
//! inhibitor overrides. Never cache permissions between menu openings.
use crate::view::{Visuals, text};
use cosmic::{
    Element,
    iced::{Alignment, Color, Length::Fill, Task, widget as iw},
    theme, widget as w,
};
use zbus::{Connection, Proxy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Suspend,
    Reboot,
    PowerOff,
}
impl Action {
    const ALL: [Self; 3] = [Self::Suspend, Self::Reboot, Self::PowerOff];

    fn name(self) -> &'static str {
        match self {
            Self::Suspend => "挂起",
            Self::Reboot => "重启",
            Self::PowerOff => "关机",
        }
    }
    fn methods(self) -> (&'static str, &'static str) {
        match self {
            Self::Suspend => ("CanSuspend", "Suspend"),
            Self::Reboot => ("CanReboot", "Reboot"),
            Self::PowerOff => ("CanPowerOff", "PowerOff"),
        }
    }
    async fn allowed(self, p: &Proxy<'_>) -> bool {
        matches!(
            p.call::<_, _, String>(self.methods().0, &())
                .await
                .as_deref(),
            Ok("yes")
        )
    }
}

async fn manager() -> zbus::Result<Proxy<'static>> {
    let conn = Connection::system().await?;
    Proxy::new(
        &conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
}
async fn available() -> Vec<Action> {
    let Ok(p) = manager().await else {
        return vec![];
    };
    let [suspend, reboot, off] = Action::ALL.map(|a| a.allowed(&p));
    let (suspend, reboot, off) = tokio::join!(suspend, reboot, off);
    Action::ALL
        .into_iter()
        .zip([suspend, reboot, off])
        .filter_map(|(action, allowed)| allowed.then_some(action))
        .collect()
}
async fn request(action: Action) -> bool {
    let Ok(p) = manager().await else { return false };
    action.allowed(&p).await
        && p.call::<_, _, ()>(action.methods().1, &(false,))
            .await
            .is_ok()
}

#[derive(Default)]
enum State {
    #[default]
    Closed,
    Loading,
    List(Vec<Action>),
    Confirm(Action),
    Pending,
    Failed,
}
#[derive(Default)]
pub struct Menu {
    pub status: crate::status::Indicators,
    state: State,
    generation: u64,
}

#[derive(Clone, Debug)]
pub enum Event {
    Toggle,
    Dismiss,
    Loaded(u64, Vec<Action>),
    Select(Action),
    Confirm(Action),
    Done(u64, bool),
}
impl Menu {
    pub fn confirming(&self) -> bool {
        matches!(self.state, State::Confirm(_))
    }
    pub fn open(&self) -> bool {
        !matches!(self.state, State::Closed)
    }
    pub fn close(&mut self) {
        self.state = State::Closed;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn update(&mut self, e: Event) -> Task<Event> {
        let id = self.generation;
        let launch = match (&self.state, e) {
            (State::Closed, Event::Toggle) => {
                self.state = State::Loading;
                return Task::perform(available(), move |actions| Event::Loaded(id, actions));
            }
            (State::Loading, Event::Loaded(g, a)) if g == id => {
                self.state = State::List(a);
                None
            }
            (State::List(items), Event::Select(action)) if items.contains(&action) => {
                if action == Action::Suspend {
                    Some(action)
                } else {
                    self.state = State::Confirm(action);
                    None
                }
            }
            (State::Confirm(a), Event::Confirm(action)) if *a == action => Some(action),
            (State::Pending, Event::Done(g, ok)) if g == id => {
                if ok {
                    self.close()
                } else {
                    self.state = State::Failed
                }
                None
            }
            (State::Pending, _) => None,
            (_, Event::Dismiss | Event::Toggle) => {
                self.close();
                None
            }
            _ => None,
        };
        if let Some(action) = launch {
            self.state = State::Pending;
            return Task::perform(request(action), move |ok| Event::Done(id, ok));
        }
        Task::none()
    }
    pub fn overlay<'a, M: Clone + 'a>(
        &self,
        scene: Element<'a, M>,
        visuals: &'a Visuals,
        map: fn(Event) -> M,
    ) -> Element<'a, M> {
        let c = visuals.colors;
        let mut layers = iw::stack![scene];
        if self.open() {
            let dim = if self.confirming() { 0.30 } else { 0. };
            let area = iw::mouse_area(
                w::container(w::Space::new())
                    .width(Fill)
                    .height(Fill)
                    .class(theme::Container::custom(move |_| iw::container::Style {
                        background: Some(Color::BLACK.scale_alpha(dim).into()),
                        ..Default::default()
                    })),
            )
            .on_release(map(Event::Dismiss));
            layers = layers.push(area);
        }
        let icon = |paths: &str| {
            let ink = if c.ink == Color::BLACK {
                "black"
            } else {
                "white"
            };
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g stroke="{ink}" fill="none" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{paths}</g></svg>"#
            );
            w::icon(w::icon::from_svg_bytes(svg.into_bytes())).size(19)
        };
        let square = |item: Element<'a, M>| w::container(item).center_x(38).center_y(38);
        let wifi = icon(if self.status.wired {
            r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>"#
        } else if self.status.online {
            r#"<path d="M2 8a16 16 0 0 1 20 0M5.5 12a11 11 0 0 1 13 0M9 16a5 5 0 0 1 6 0M12 20v-.3"/>"#
        } else {
            r#"<path d="M3 3l18 18M2 8l2-1M9 5a16 16 0 0 1 13 3M5.5 12l2-1m6-1 5 2M9 16a5 5 0 0 1 6 0M12 20v-.3"/>"#
        });
        let battery = if let Some(level) = self.status.percent {
            let fill = if self.status.charging {
                r#"<path d="M12 8l-3 4h4l-3 4"/>"#.to_owned()
            } else {
                format!(
                    r#"<rect x="4" y="8.5" width="{}" height="7" rx="1" stroke-width="0" fill="{}"/>"#,
                    level as f32 * 0.13,
                    if c.ink == Color::BLACK {
                        "black"
                    } else {
                        "white"
                    }
                )
            };
            icon(&format!(
                r#"<rect x="1.5" y="6" width="18" height="12" rx="3"/><path d="M22 10v4"/>{fill}"#
            ))
        } else {
            icon(r#"<path d="M8 3v5m8-5v5M5 8h14v3a7 7 0 0 1-14 0zM12 18v4"/>"#)
        };
        let shutdown = icon(r#"<path d="M12 2v9M6.5 5.5a9 9 0 1 0 11 0"/>"#);
        let controls = w::row([])
            .spacing(4)
            .align_y(Alignment::Center)
            .push(square(
                w::container(text("US", 11., c.ink))
                    .center_x(21)
                    .center_y(19)
                    .class(theme::Container::custom(move |_| iw::container::Style {
                        border: cosmic::iced::Border {
                            color: c.ink,
                            width: 1.5,
                            radius: 4.into(),
                        },
                        ..Default::default()
                    }))
                    .into(),
            ))
            .push(square(wifi.into()))
            .push(square(battery.into()))
            .push(crate::view::option(
                square(shutdown.into()).into(),
                Some(map(Event::Toggle)),
                c,
                false,
            ));
        let mut column = w::column([])
            .align_x(Alignment::End)
            .spacing(10)
            .push(visuals.popup(controls.into()));
        if self.open() {
            let mut list = w::column([]).spacing(6).align_x(Alignment::Center);
            let option = |name: &str, e: Option<Event>, accent: bool| {
                let ink = if e.is_none() {
                    c.ink.scale_alpha(0.45)
                } else if accent {
                    c.mark
                } else {
                    c.ink
                };
                crate::view::option(
                    w::container(text(name, 14., ink))
                        .center_x(138)
                        .center_y(36)
                        .into(),
                    e.map(map),
                    c,
                    accent,
                )
            };
            match &self.state {
                State::Loading | State::List(_) => {
                    for a in Action::ALL {
                        let enabled =
                            matches!(&self.state, State::List(items) if items.contains(&a));
                        list =
                            list.push(option(a.name(), enabled.then_some(Event::Select(a)), false));
                    }
                }
                State::Confirm(a) => {
                    list = list
                        .push(text(format!("确认{}？", a.name()), 17., c.ink))
                        .push(text("未保存的内容可能丢失", 14., c.ink))
                        .push(w::Space::new().height(4))
                        .push(option(a.name(), Some(Event::Confirm(*a)), true))
                        .push(option("取消", Some(Event::Dismiss), false));
                }
                State::Pending => list = list.push(text("正在请求…", 14., c.ink)),
                State::Failed => list = list.push(text("操作未获允许或失败", 14., c.ink)),
                State::Closed => unreachable!(),
            }
            let panel = visuals.popup(
                w::container(list)
                    .padding(if self.confirming() { 24 } else { 12 })
                    .into(),
            );
            if self.confirming() {
                // Keep confirmation away from the menu to reject accidental double clicks.
                return layers
                    .push(w::container(panel).center_x(Fill).center_y(Fill))
                    .into();
            }
            column = column.push(iw::opaque(panel));
        }
        layers
            .push(
                w::container(column)
                    .width(Fill)
                    .height(Fill)
                    .padding([24, 28, 0, 24])
                    .align_x(Alignment::End)
                    .align_y(Alignment::Start),
            )
            .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_menu_labels() {
        assert_eq!(Action::ALL.map(|a| a.name()), ["挂起", "重启", "关机"]);
    }

    #[test]
    fn checks_permission_generation_and_confirmation() {
        let mut menu = Menu::default();
        let _ = menu.update(Event::Toggle);
        let _ = menu.update(Event::Dismiss);
        let _ = menu.update(Event::Toggle);
        let _ = menu.update(Event::Loaded(0, vec![Action::PowerOff]));
        assert!(matches!(menu.state, State::Loading));
        for a in Action::ALL {
            let _ = menu.update(Event::Select(a));
            assert!(matches!(menu.state, State::Loading));
        }
        let _ = menu.update(Event::Loaded(1, vec![Action::Reboot]));
        let _ = menu.update(Event::Select(Action::Suspend));
        let _ = menu.update(Event::Confirm(Action::Reboot));
        assert!(matches!(menu.state, State::List(_)));
        let _ = menu.update(Event::Select(Action::Reboot));
        let _ = menu.update(Event::Select(Action::Reboot));
        let _ = menu.update(Event::Confirm(Action::PowerOff));
        assert!(matches!(menu.state, State::Confirm(Action::Reboot)));
        let _ = menu.update(Event::Dismiss);
        let _ = menu.update(Event::Confirm(Action::Reboot));
        assert!(!menu.open());
    }
}
