// SPDX-License-Identifier: GPL-3.0-only
//! Shared controls. Ask login1 as the current account, without elevation or
//! inhibitor overrides. Never cache permissions between menu openings.
use crate::{
    theme::Colors,
    view::{button, text},
};
use cosmic::{
    Element,
    iced::{self, Alignment, Color, Length::Fill, Task, widget as iw},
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
    fn name(self) -> &'static str {
        match self {
            Self::Suspend => "挂起",
            Self::Reboot => "重新启动",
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
    let mut found = vec![];
    for action in [Action::Suspend, Action::Reboot, Action::PowerOff] {
        if action.allowed(&p).await {
            found.push(action)
        }
    }
    found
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
        c: Colors,
        map: fn(Event) -> M,
    ) -> Element<'a, M> {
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
        let icon = w::icon(w::icon::from_svg_bytes(if c.ink == Color::BLACK {
            DARK
        } else {
            LIGHT
        }))
        .size(18);
        let toggle = button(
            w::container(icon).center_x(38).center_y(38).into(),
            Some(map(Event::Toggle)),
            c,
            false,
        );
        let mut column = w::column([]).align_x(Alignment::End).spacing(10);
        if self.open() {
            let mut list = w::column([]).spacing(6).align_x(Alignment::Center);
            let option = |name: &str, e: Event, accent: bool| {
                button(
                    w::container(text(name, 14., if accent { c.mark } else { c.ink }))
                        .center_x(138)
                        .center_y(36)
                        .into(),
                    Some(map(e)),
                    c,
                    accent,
                )
            };
            match &self.state {
                State::List(items) if !items.is_empty() => {
                    for &a in items {
                        list = list.push(option(a.name(), Event::Select(a), false));
                    }
                }
                State::Confirm(a) => {
                    list = list
                        .push(text(format!("确认{}？", a.name()), 17., c.ink))
                        .push(text("未保存的内容可能丢失", 14., c.ink))
                        .push(w::Space::new().height(4))
                        .push(option(a.name(), Event::Confirm(*a), true))
                        .push(option("取消", Event::Dismiss, false));
                }
                _ => {
                    list = list.push(text(
                        match self.state {
                            State::Loading => "正在检查权限…",
                            State::Pending => "正在请求…",
                            State::Failed => "操作未获允许或失败",
                            _ => "暂无可用操作",
                        },
                        14.,
                        c.ink,
                    ))
                }
            }
            let panel = w::container(list)
                .padding(if self.confirming() { 24 } else { 12 })
                .class(theme::Container::custom(move |_| iw::container::Style {
                    background: Some(c.glass.into()),
                    border: iced::Border {
                        width: 1.,
                        radius: 20.into(),
                        color: Color::WHITE.scale_alpha(0.36),
                    },
                    shadow: iced::Shadow {
                        color: Color::BLACK.scale_alpha(0.28),
                        offset: iced::Vector::new(0., 5.),
                        blur_radius: 18.,
                    },
                    ..Default::default()
                }));
            if self.confirming() {
                // Keep confirmation away from the menu to reject accidental double clicks.
                return layers
                    .push(w::container(panel).center_x(Fill).center_y(Fill))
                    .into();
            }
            column = column.push(panel);
        }
        layers
            .push(
                w::container(column.push(toggle))
                    .width(Fill)
                    .height(Fill)
                    .padding([0, 28, 24, 24])
                    .align_x(Alignment::End)
                    .align_y(Alignment::End),
            )
            .into()
    }
}
const DARK:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M10 2v8M6 4.8a7 7 0 1 0 8 0" stroke="black" stroke-width="1.8" stroke-linecap="round" fill="none"/></svg>"#;
const LIGHT:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M10 2v8M6 4.8a7 7 0 1 0 8 0" stroke="white" stroke-width="1.8" stroke-linecap="round" fill="none"/></svg>"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_permission_generation_and_confirmation() {
        let mut menu = Menu::default();
        let _ = menu.update(Event::Toggle);
        let _ = menu.update(Event::Dismiss);
        let _ = menu.update(Event::Toggle);
        let _ = menu.update(Event::Loaded(0, vec![Action::PowerOff]));
        assert!(matches!(menu.state, State::Loading));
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
