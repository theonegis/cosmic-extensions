// SPDX-License-Identifier: GPL-3.0-only
use crate::session::{self, Outcome};
use cosmic::{
    Element,
    app::{Core, Settings, Task},
    iced::{self, Alignment, Color, Length::Fill, Subscription, window},
    theme, widget as w,
};
use dam_greeter::power;
use dam_greeter::view::{self, Visuals};
use greetd_ipc::Request;
use std::{env, fs, os::unix::net::UnixStream, path::PathBuf, sync::Arc};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, PartialEq)]
enum Step {
    User,
    Secret,
    Visible,
    Busy,
}

#[derive(Clone)]
enum Msg {
    Input(Zeroizing<String>),
    Submit,
    Switch,
    Menu,
    Select(usize),
    Reply(Option<Outcome>),
    Power(power::Event),
    Status(dam_greeter::status::Indicators),
    Tick,
    Refocus,
    Open(window::Id),
}
impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("LoginEvent")
    }
}
struct Login {
    core: Core,
    socket: Arc<UnixStream>,
    step: Step,
    name: String,
    prompt: String,
    notice: String,
    entry: Zeroizing<String>,
    data: Vec<session::Session>,
    selected: usize,
    menu: bool,
    power: power::Menu,
    visuals: Visuals,
}

pub fn run(base: PathBuf) -> iced::Result {
    if env::var_os("GREETD_SOCK").is_none() || env::var_os("WAYLAND_DISPLAY").is_none() {
        std::process::exit(1)
    }
    cosmic::app::run::<Login>(
        Settings::default()
            .antialiasing(true)
            .debug(false)
            .client_decorations(true)
            .transparent(false)
            .exit_on_close(false)
            .default_font(iced::Font::with_name("OPPO Sans")),
        base,
    )
}
impl Login {
    fn dispatch(&mut self, request: Request) -> Task<Msg> {
        self.menu = false;
        self.step = Step::Busy;
        self.entry.zeroize();
        self.notice.clear();
        let socket = self.socket.clone();
        let username = self.name.clone();
        let start = self.data[self.selected].start();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    session::converse(&socket, request, username, start)
                })
                .await
                .ok()
                .flatten()
            },
            |out| Msg::Reply(out).into(),
        )
    }
    fn input(&self) -> Element<'_, Msg> {
        let c = self.visuals.colors;
        if self.power.open() {
            let prompt =
                w::container(view::text(&self.prompt, 15., c.ink.scale_alpha(0.81))).width(Fill);
            return self.visuals.field(prompt.into(), None);
        }
        let style = move |_: &cosmic::Theme| w::text_input::Appearance {
            background: Color::TRANSPARENT.into(),
            border_radius: 0.into(),
            border_width: 0.,
            border_offset: None,
            border_color: Color::TRANSPARENT,
            icon_color: None,
            text_color: Some(c.ink),
            placeholder_color: c.ink.scale_alpha(0.81),
            selected_text_color: c.mark,
            selected_fill: c.accent,
            label_color: c.ink,
        };
        let mut entry = w::text_input(self.prompt.as_str(), self.entry.as_str())
            .id("login".into())
            .size(15)
            .padding(0)
            .style(theme::TextInput::Custom {
                active: Box::new(style),
                focused: Box::new(style),
                error: Box::new(style),
                disabled: Box::new(style),
                hovered: Box::new(style),
            });
        if self.step == Step::Secret || self.step == Step::Busy {
            entry = entry.password()
        }
        if self.step != Step::Busy {
            entry = entry
                .on_unfocus(Msg::Refocus)
                .on_input(|s| Msg::Input(Zeroizing::new(s)))
                .on_submit(|mut s| {
                    s.zeroize();
                    Msg::Submit
                });
        }
        self.visuals.field(
            entry.into(),
            (self.step != Step::Busy).then_some(Msg::Submit),
        )
    }
    fn footer(&self) -> Element<'_, Msg> {
        let c = self.visuals.colors;
        let enabled = self.step != Step::Busy;
        let item = |s: String, msg: Option<Msg>, selected: bool| {
            view::button(
                w::container(view::text(s, 14., if selected { c.mark } else { c.ink }))
                    .padding([0, 14])
                    .center_y(38)
                    .into(),
                msg,
                c,
                selected,
            )
        };
        let mut choices = w::column([]).spacing(5).align_x(Alignment::End);
        if self.menu {
            let mut sessions = w::column([]).spacing(5);
            for (i, s) in self.data.iter().enumerate() {
                let selected = i == self.selected;
                sessions = sessions.push(view::option(
                    w::container(view::text(
                        s.name.clone(),
                        14.,
                        if selected { c.mark } else { c.ink },
                    ))
                    .padding([0, 14])
                    .center_y(38)
                    .into(),
                    Some(Msg::Select(i)),
                    c,
                    selected,
                ))
            }
            choices = choices.push(
                self.visuals
                    .popup(w::container(sessions).padding(10).into()),
            );
        }
        choices = choices.push(item(
            format!("{}  ⌄", self.data[self.selected].name),
            enabled.then_some(Msg::Menu),
            false,
        ));
        let row = w::row([])
            .align_y(Alignment::End)
            .push(item(
                "切换用户".into(),
                (enabled && self.step != Step::User).then_some(Msg::Switch),
                false,
            ))
            .push(w::Space::new().width(Fill))
            .push(choices);
        w::container(row)
            .padding([0, 28, 24, 24])
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::End)
            .into()
    }
}
impl cosmic::Application for Login {
    type Executor = cosmic::SingleThreadExecutor;
    type Message = Msg;
    type Flags = PathBuf;
    const APP_ID: &'static str = "local.dam.Greeter";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(mut core: Core, base: PathBuf) -> (Self, Task<Msg>) {
        core.window.use_template = false;
        let socket = Arc::new(
            UnixStream::connect(env::var_os("GREETD_SOCK").unwrap()).expect("greetd unavailable"),
        );
        let data = session::sessions();
        assert!(!data.is_empty());
        let name = fs::read_to_string(base.join("user"))
            .expect("default user")
            .trim()
            .to_string();
        let visuals = Visuals::new(&base, &name);
        let mut ui = Self {
            core,
            socket,
            data,
            step: Step::Busy,
            visuals,
            name: name.clone(),
            selected: 0,
            menu: false,
            power: power::Menu::default(),
            prompt: String::new(),
            notice: String::new(),
            entry: Zeroizing::default(),
        };
        let req = ui.dispatch(Request::CreateSession { username: name });
        (ui, req)
    }
    fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            Subscription::run(dam_greeter::status::watch).map(Msg::Status),
            window::open_events().map(Msg::Open),
            Subscription::run(view::minutes).map(|_| Msg::Tick),
        ])
    }
    fn view(&self) -> Element<'_, Msg> {
        let scene = self.visuals.scene(
            if self.name.is_empty() {
                "其他用户"
            } else {
                &self.name
            },
            (!self.power.confirming()).then(|| self.input()),
            &self.notice,
            (!self.power.confirming()).then(|| self.footer()),
        );
        if self.step == Step::Busy {
            scene
        } else {
            self.power.overlay(scene, &self.visuals, Msg::Power)
        }
    }
    fn on_escape(&mut self) -> Task<Msg> {
        self.menu = false;
        self.update(Msg::Power(power::Event::Dismiss))
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open(id) => return window::set_mode(id, window::Mode::Fullscreen),
            Msg::Reply(None) => std::process::exit(1),
            Msg::Reply(Some(Outcome::Started)) => return iced::exit(),
            Msg::Reply(Some(out)) => {
                match out {
                    Outcome::Switch(failed) => {
                        self.name.clear();
                        self.visuals.account("");
                        self.step = Step::User;
                        self.prompt = "输入用户名".into();
                        if failed {
                            self.notice = "登录未成功，请重试".into();
                        }
                    }
                    Outcome::Prompt {
                        secret,
                        prompt,
                        notice,
                    } => {
                        self.step = if secret { Step::Secret } else { Step::Visible };
                        self.prompt = prompt;
                        self.notice = notice;
                    }
                    Outcome::Started => unreachable!(),
                }
                return w::text_input::focus("login".into());
            }
            Msg::Status(reading) => self.power.status = reading,
            _ if self.step == Step::Busy => (),
            Msg::Power(e) => {
                self.menu = false;
                if matches!(e, power::Event::Toggle) {
                    self.entry.zeroize()
                }
                let t = self.power.update(e).map(|e| Msg::Power(e).into());
                if !self.power.open() {
                    return Task::batch([t, w::text_input::focus("login".into())]);
                }
                return t;
            }
            _ if self.power.open() => (),
            Msg::Refocus if !self.menu => return w::text_input::focus("login".into()),
            Msg::Input(s) => {
                if self.step == Step::Secret && !dam_greeter::password_text(&s) {
                    self.notice = dam_greeter::INPUT_HINT.into();
                } else {
                    if self.notice == dam_greeter::INPUT_HINT {
                        self.notice.clear();
                    }
                    self.entry = s;
                }
            }
            Msg::Submit if self.notice == dam_greeter::INPUT_HINT => return Task::none(),
            Msg::Submit => {
                let req = if self.step == Step::User {
                    let name = self.entry.trim().to_owned();
                    if name.is_empty() {
                        return Task::none();
                    }
                    self.name = name.clone();
                    self.visuals.account(&name);
                    Request::CreateSession { username: name }
                } else {
                    Request::PostAuthMessageResponse {
                        response: Some(std::mem::take(&mut *self.entry)),
                    }
                };
                return self.dispatch(req);
            }
            Msg::Switch if self.step != Step::User => return self.dispatch(Request::CancelSession),
            Msg::Menu => self.menu = !self.menu,
            Msg::Select(i) if i < self.data.len() => {
                self.menu = false;
                self.selected = i;
                return w::text_input::focus("login".into());
            }
            _ => (),
        }
        Task::none()
    }
}
