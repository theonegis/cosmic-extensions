// SPDX-License-Identifier: GPL-3.0-only
mod banners;
mod control;
mod network;
mod notify;
mod popup;
mod power;
use cosmic::{
    Element,
    app::{Core, Task},
    cosmic_config::ConfigSet,
    iced::{self, Alignment, Length, Subscription, window::Id},
    surface::action::{app_popup, destroy_popup},
    widget::{self as w, button, icon, text},
};
use notify::{Command, Notice};
use std::{collections::HashSet, process::Command as Child};

#[derive(Clone, Debug)]
enum Msg {
    Scroll(popup::Event),
    Open,
    Battery(power::Power),
    PowerReady(tokio::sync::mpsc::Sender<Option<power::Action>>),
    PowerAction(power::Action),
    Network(network::Event),
    Failure(Option<&'static str>),
    Close(Id),
    Surface(cosmic::surface::Action),
    New(Notice),
    Dismiss(Vec<u32>),
    Remove(u32),
    Invoke(u32, String),
    Toggle(bool),
    Muted(bool),
    Settings,
    Expand(String),
    Ready(tokio::sync::mpsc::Sender<Command>),
    Offline,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Notifications,
    Workspaces,
    Grid,
    Battery,
    Network,
}
#[derive(Default)]
struct App {
    core: Core,
    power: power::View,
    power_tx: Option<tokio::sync::mpsc::Sender<Option<power::Action>>>,
    network: network::View,
    error: Option<&'static str>,
    mode: Mode,
    popup: Option<Id>,
    scroll: popup::Scroll,
    history: Vec<Notice>,
    expanded: HashSet<String>,
    muted: bool,
    channel: Option<tokio::sync::mpsc::Sender<Command>>,
    offline: bool,
}
fn launch(command: &str, args: &[&str]) {
    if let Ok(mut child) = Child::new(command)
        .args(args)
        .env_remove("COSMIC_NOTIFICATIONS")
        .env_remove("WAYLAND_SOCKET")
        .spawn()
    {
        std::thread::spawn(move || child.wait());
    }
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Message = Msg;
    type Flags = ();
    const APP_ID: &'static str = "local.cosmic.ShellKit";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(core: Core, _: ()) -> (Self, Task<Msg>) {
        let mode = match std::env::args().nth(1).as_deref() {
            Some("overview") => Mode::Workspaces,
            Some("network") => Mode::Network,
            Some("battery") => Mode::Battery,
            Some("grid") => Mode::Grid,
            _ => Mode::Notifications,
        };
        (
            Self {
                core,
                mode,
                ..Default::default()
            },
            Task::none(),
        )
    }
    fn subscription(&self) -> Subscription<Msg> {
        if self.mode == Mode::Network {
            return Subscription::run(control::network_events);
        }
        if self.mode == Mode::Battery {
            return Subscription::run(control::power_events);
        }
        if self.mode == Mode::Notifications {
            Subscription::run(notify::watch)
        } else {
            Subscription::none()
        }
    }
    fn on_close_requested(&self, id: Id) -> Option<Msg> {
        Some(Msg::Close(id))
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Scroll(event) => return self.scroll.update(event),
            Msg::Battery(p) => self.power.data = p,
            Msg::PowerReady(tx) => {
                self.power_tx = Some(tx);
                self.error = None;
            }
            Msg::PowerAction(a) => self.power_action(a),
            Msg::Network(e) => {
                let cancel = self.popup.is_none() && matches!(e, network::Event::Ask(..));
                self.network.update(e, &mut self.error);
                if cancel {
                    self.network.close();
                }
            }
            Msg::Failure(s) => self.error = s,
            Msg::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(a),
                ));
            }
            Msg::Close(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.scroll = Default::default();
                    self.end_drag();
                    self.network.close();
                    self.expanded.clear()
                }
            }
            Msg::Open => match self.mode {
                Mode::Workspaces => launch("cosmic-workspaces", &[]),
                Mode::Grid => launch("cosmic-app-library", &[]),
                Mode::Network | Mode::Battery | Mode::Notifications => {
                    if let Some(id) = self.popup {
                        let _ = self.update(Msg::Close(id));
                        return self.update(Msg::Surface(destroy_popup(id)));
                    } else {
                        if let Some(tx) = &self.power_tx {
                            let _ = tx.try_send(None);
                        }
                        self.network.scan();
                        return self.update(Msg::Surface(app_popup::<Self>(
                            |_| Default::default(),
                            |app| {
                                let id = Id::unique();
                                app.popup = Some(id);
                                app.core.applet.get_popup_settings(
                                    app.core.main_window_id().unwrap(),
                                    id,
                                    None,
                                    None,
                                    None,
                                )
                            },
                            Some(Box::new(|app| {
                                Element::from(
                                    popup::container(&app.core.applet, app.content()).limits(
                                        iced::Limits::NONE
                                            .min_width(384.)
                                            .max_width(384.)
                                            .min_height(1.)
                                            .max_height(650.),
                                    ),
                                )
                                .map(cosmic::Action::App)
                            })),
                        )));
                    }
                }
            },
            Msg::New(n) => notify::record(&mut self.history, n),
            Msg::Ready(tx) => {
                self.channel = Some(tx);
                self.offline = false
            }
            Msg::Offline => self.offline = true,
            Msg::Invoke(id, a) => {
                self.send(Command::Invoke(id, a));
                if self.popup.is_some() {
                    return self.update(Msg::Open);
                }
            }
            Msg::Dismiss(ids) => {
                self.history.retain(|n| !ids.contains(&n.id));
                self.send(Command::Clear(ids))
            }
            Msg::Remove(id) => self.history.retain(|n| n.id != id),
            Msg::Expand(a) => {
                if !self.expanded.remove(&a) {
                    self.expanded.insert(a);
                }
            }
            Msg::Settings => {
                launch(
                    "cosmic-settings",
                    &[match self.mode {
                        Mode::Network => "network",
                        Mode::Battery => "power",
                        _ => "notifications",
                    }],
                );
                if self.popup.is_some() {
                    return self.update(Msg::Open);
                }
            }
            Msg::Muted(on) => self.muted = on,
            Msg::Toggle(on) => {
                if let Some(c) = notify::config()
                    && c.set(notify::KEY, on).is_ok()
                {
                    self.muted = on
                }
            }
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        if matches!(self.mode, Mode::Battery | Mode::Network) {
            let a = &self.core.applet;
            let icon = if self.mode == Mode::Network {
                control::art(self.network.icon())
            } else {
                control::art(&self.power.data.icon())
            };
            if self.mode == Mode::Battery
                && let Some(percent) = self.percent()
            {
                let row = w::row([])
                    .align_y(Alignment::Center)
                    .spacing(4)
                    .push(w::icon(icon).size(a.suggested_size(true).0))
                    .push(a.text(percent));
                return a.button_from_element(row, true).on_press(Msg::Open).into();
            }
            return a.icon_button_from_handle(icon).on_press(Msg::Open).into();
        }
        macro_rules! svg {
            ($n:literal) => {
                include_bytes!(concat!("../../cosmic-tabler-icons/assets/", $n, ".svg")).as_slice()
            };
        }
        let asset = match self.mode {
            Mode::Workspaces => svg!("layout-dashboard"),
            Mode::Grid => svg!("apps"),
            _ if self.muted => svg!("bell-off"),
            _ if !self.history.is_empty() => svg!("bell-ringing"),
            _ => svg!("bell"),
        };
        self.core
            .applet
            .icon_button_from_handle(icon::from_svg_bytes(asset).symbolic(true))
            .on_press(Msg::Open)
            .into()
    }
    fn style(&self) -> Option<iced::theme::Style> {
        Some(cosmic::applet::style())
    }
    fn view_window(&self, _: Id) -> Element<'_, Msg> {
        self.content()
    }
}
impl App {
    fn send(&self, cmd: Command) {
        if let Some(tx) = &self.channel {
            let _ = tx.try_send(cmd);
        }
    }
    fn content(&self) -> Element<'_, Msg> {
        if self.mode == Mode::Battery {
            return self.battery_content();
        }
        if self.mode == Mode::Network {
            return self.network.content(self.error, &self.scroll);
        }
        let header = w::row([])
            .align_y(Alignment::Center)
            .push(text::title3("通知中心").width(Length::Fill))
            .push(
                button::icon(icon::from_name("preferences-system-symbolic"))
                    .on_press(Msg::Settings),
            );
        let dnd = w::toggler(self.muted)
            .label("勿扰模式".to_owned())
            .width(Length::Fill)
            .spacing(12)
            .on_toggle(Msg::Toggle);
        let mut panel = w::column([])
            .spacing(14)
            .padding(16)
            .push(header)
            .push(dnd)
            .push(w::divider::horizontal::light());
        if self.offline {
            panel = panel.push(text("无法连接通知服务"));
        }
        if self.history.is_empty() {
            return panel
                .push(
                    w::container(text("暂无通知"))
                        .padding(24)
                        .center_x(Length::Fill),
                )
                .into();
        }
        let mut groups = w::column([]).spacing(12);
        let mut seen = HashSet::new();
        for first in &self.history {
            if !seen.insert(&first.app) {
                continue;
            }
            let entries = self.history.iter().filter(|n| n.app == first.app);
            let ids = entries.clone().map(|n| n.id).collect::<Vec<_>>();
            let unfolded = self.expanded.contains(&first.app);
            let mut head = w::row([])
                .align_y(Alignment::Center)
                .push(text::heading(&first.app).width(Length::Fill));
            if ids.len() > 1 {
                head = head
                    .push(
                        button::text(if unfolded {
                            "收起".into()
                        } else {
                            format!("展开 {}", ids.len())
                        })
                        .on_press(Msg::Expand(first.app.clone())),
                    )
                    .push(button::text("清除").on_press(Msg::Dismiss(ids)));
            }
            groups = groups.push(head);
            for entry in entries.take(if unfolded { 100 } else { 1 }) {
                let mut info = w::column([])
                    .width(Length::Fill)
                    .spacing(4)
                    .push(text::body(&entry.summary));
                if !entry.body.is_empty() {
                    info = info.push(text::body(&entry.body));
                }
                let ago = entry.time.elapsed().as_secs() / 60;
                info = info.push(text::caption(if ago == 0 {
                    "刚刚".to_owned()
                } else {
                    format!("{ago} 分钟前")
                }));
                let close = button::icon(icon::from_name("window-close-symbolic"))
                    .on_press(Msg::Dismiss(vec![entry.id]));
                groups = groups.push(
                    w::row([])
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(
                            button::custom(info)
                                .width(Length::Fill)
                                .padding([8, 12])
                                .class(cosmic::theme::Button::ListItem([12.; 4]))
                                .on_press(entry.activate()),
                        )
                        .push(close),
                );
                let mut actions = w::row([]).spacing(8).push(w::space::horizontal());
                for (key, label) in entry.actions.iter().filter(|a| a.0 != "default").take(2) {
                    actions = actions.push(
                        button::text(label.as_str()).on_press(Msg::Invoke(entry.id, key.clone())),
                    )
                }
                if entry.actions.iter().any(|a| a.0 != "default") {
                    groups = groups.push(actions);
                }
            }
        }
        panel
            .push(self.scroll.list(0, groups, Length::Fill))
            .push(
                w::row([]).push(w::space::horizontal()).push(
                    button::text("清除全部")
                        .on_press(Msg::Dismiss(self.history.iter().map(|n| n.id).collect())),
                ),
            )
            .height(550)
            .into()
    }
}
fn main() -> cosmic::iced::Result {
    if std::env::args().nth(1).as_deref() == Some("banners") {
        return banners::run();
    }
    cosmic::applet::run::<App>(())
}
