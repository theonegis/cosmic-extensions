// SPDX-License-Identifier: GPL-3.0-only
use super::{auth, session};
use cosmic::{
    Element,
    app::{Core, Settings, Task},
    iced::{
        self, Subscription,
        event::{
            PlatformSpecific,
            wayland::{Event as Wayland, OutputEvent, SessionLockEvent as Lock},
        },
        keyboard::{self, Key, key::Named},
        platform_specific::shell::commands::{
            keyboard_shortcuts_inhibit::inhibit_shortcuts, session_lock as protocol,
        },
        window::Id,
    },
};
use dam_greeter::{power, view};
use std::{collections::HashMap, time::Duration};
use wayland_client::protocol::wl_output::WlOutput;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone)]
pub(crate) enum Msg {
    Ready(session::Reports),
    Lock,
    Sleep(bool),
    Disconnected,
    Wayland(Wayland),
    Key(keyboard::Event),
    Reveal,
    Submit,
    Power(power::Event),
    Status(dam_greeter::status::Indicators),
    Tick,
    Hide(u64),
    Verified(u64, bool),
}
// Do not expose typed characters to tracing.
impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("LockerEvent")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Requesting,
    AwaitAck,
    Locked,
    Releasing,
}
pub(crate) struct Locker {
    core: Core,
    outputs: HashMap<WlOutput, Id>,
    report: Option<session::Reports>,
    phase: Phase,
    focus: Option<Id>,
    sleeping: bool,
    relock: bool,
    busy: bool,
    secret: Zeroizing<String>,
    notice: &'static str,
    show: bool,
    activity: u64,
    epoch: u64,
    power: power::Menu,
    name: String,
    visuals: view::Visuals,
}

pub(crate) fn run(user: auth::User) -> iced::Result {
    cosmic::app::run::<Locker>(
        Settings::default()
            .no_main_window(true)
            .exit_on_close(false)
            .antialiasing(true)
            .debug(false),
        user,
    )
}
fn events(evt: iced::Event, _: iced::event::Status, _: Id) -> Option<Msg> {
    match evt {
        iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
            e @ (Wayland::Output(..) | Wayland::SessionLock(_)),
        )) => Some(Msg::Wayland(e)),
        iced::Event::Keyboard(k @ keyboard::Event::KeyPressed { .. }) => Some(Msg::Key(k)),
        iced::Event::Mouse(
            iced::mouse::Event::CursorMoved { .. } | iced::mouse::Event::ButtonPressed(_),
        )
        | iced::Event::Touch(_) => Some(Msg::Reveal),
        _ => None,
    }
}
impl Locker {
    fn clear(&mut self) {
        self.power.close();
        self.secret.zeroize();
        self.notice = "";
        self.show = false;
        self.epoch = self.epoch.wrapping_add(1);
    }
    fn request(&mut self) -> Task<Msg> {
        self.clear();
        match self.phase {
            Phase::Idle => {
                self.phase = Phase::Requesting;
                return protocol::lock();
            }
            Phase::Releasing => self.relock = true,
            _ => (),
        }
        Task::none()
    }
    fn report(&self, value: bool) {
        if let Some(tx) = &self.report {
            let _ = tx.send(value);
        }
    }
    fn reveal(&mut self) -> Task<Msg> {
        self.show = true;
        self.activity += 1;
        let id = self.activity;
        Task::perform(
            async { tokio::time::sleep(Duration::from_secs(15)).await },
            move |_| Msg::Hide(id).into(),
        )
    }
    fn submit(&mut self) -> Task<Msg> {
        if self.busy
            || self.sleeping
            || self.secret.is_empty()
            || self.phase != Phase::Locked
            || self.notice == dam_greeter::INPUT_HINT
        {
            return Task::none();
        }
        self.busy = true;
        let secret =
            std::mem::replace(&mut self.secret, Zeroizing::new(String::with_capacity(512)));
        let epoch = self.epoch;
        Task::perform(
            async move {
                let ok = tokio::task::spawn_blocking(move || auth::verify(secret))
                    .await
                    .unwrap_or(false);
                if !ok {
                    tokio::time::sleep(Duration::from_millis(900)).await
                }
                ok
            },
            move |ok| Msg::Verified(epoch, ok).into(),
        )
    }
}
impl cosmic::Application for Locker {
    type Executor = cosmic::SingleThreadExecutor;
    type Message = Msg;
    type Flags = auth::User;
    const APP_ID: &'static str = "local.dam.Locker";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(core: Core, user: auth::User) -> (Self, Task<Msg>) {
        (
            Self {
                core,
                outputs: HashMap::new(),
                report: None,
                phase: Phase::Idle,
                focus: None,
                sleeping: false,
                relock: false,
                busy: false,
                secret: Zeroizing::new(String::with_capacity(512)),
                notice: "",
                show: false,
                activity: 0,
                epoch: 0,
                power: power::Menu::default(),
                name: user.name,
                visuals: view::Visuals::new(
                    std::env::current_exe().unwrap().parent().unwrap(),
                    user.login.to_str().unwrap_or(""),
                ),
            },
            Task::none(),
        )
    }
    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![
            Subscription::run(session::events),
            iced::event::listen_raw(events),
        ];
        if self.phase == Phase::Locked {
            subs.push(Subscription::run(dam_greeter::status::watch).map(Msg::Status));
            subs.push(Subscription::run(view::minutes).map(|_| Msg::Tick))
        }
        Subscription::batch(subs)
    }
    fn view(&self) -> Element<'_, Msg> {
        cosmic::widget::Space::new().into()
    }
    fn view_window(&self, id: Id) -> Element<'_, Msg> {
        if self.phase == Phase::Locked && self.outputs.values().any(|v| *v == id) {
            let field = (self.show && !self.power.confirming()).then(|| {
                let value = if self.busy {
                    "正在验证…".to_string()
                } else if self.focus.is_none() && !self.sleeping {
                    "请点按此处输入密码".to_string()
                } else if self.secret.is_empty() {
                    "输入密码".to_string()
                } else {
                    "•".repeat(self.secret.chars().count().min(14))
                };
                let entry =
                    cosmic::widget::container(view::text(value, 15., self.visuals.colors.ink))
                        .width(iced::Length::Fill)
                        .into();
                self.visuals
                    .field(entry, (!self.busy && !self.sleeping).then_some(Msg::Submit))
            });
            let scene = self.visuals.scene(&self.name, field, self.notice, None);
            if self.show && !self.busy && !self.sleeping {
                self.power.overlay(scene, &self.visuals, Msg::Power)
            } else {
                scene
            }
        } else {
            self.view()
        }
    }
    fn update(&mut self, m: Msg) -> Task<Msg> {
        match m {
            Msg::Ready(tx) => self.report = Some(tx),
            Msg::Disconnected => {
                self.report = None;
                if self.phase == Phase::Idle {
                    std::process::exit(4)
                } else {
                    self.clear()
                }
            }
            Msg::Lock => return self.request(),
            Msg::Sleep(s) => {
                self.sleeping = s;
                if s {
                    return self.request();
                } else if self.phase == Phase::Locked {
                    return self.reveal();
                }
            }
            Msg::Wayland(Wayland::Output(OutputEvent::Created(_), output)) => {
                if !self.outputs.contains_key(&output) {
                    let id = Id::unique();
                    self.outputs.insert(output.clone(), id);
                    if matches!(self.phase, Phase::Locked | Phase::AwaitAck) {
                        return protocol::get_lock_surface(id, output);
                    }
                }
            }
            Msg::Wayland(Wayland::Output(OutputEvent::Removed, output)) => {
                if let Some(id) = self.outputs.remove(&output)
                    && matches!(self.phase, Phase::Locked | Phase::AwaitAck)
                {
                    self.clear();
                    if self.focus == Some(id) {
                        self.focus = None;
                    }
                    return protocol::destroy_lock_surface(id);
                }
            }
            // Only the focused lock surface may inhibit shortcuts. Some compositors
            // consume bound Super chords even though their actions are disabled.
            Msg::Wayland(Wayland::SessionLock(Lock::Focused(_, id)))
                if matches!(self.phase, Phase::AwaitAck | Phase::Locked)
                    && self.outputs.values().any(|v| *v == id) =>
            {
                self.focus = Some(id);
                return inhibit_shortcuts(true).discard();
            }
            Msg::Wayland(Wayland::SessionLock(Lock::Unfocused(_, id)))
                if self.focus == Some(id) =>
            {
                self.focus = None;
                return inhibit_shortcuts(false).discard();
            }
            Msg::Wayland(Wayland::SessionLock(Lock::Locked)) if self.phase == Phase::Requesting => {
                self.phase = Phase::AwaitAck;
                // Pinned iced emits Locked once on request and again for the compositor acknowledgement.
                let mut tasks = vec![];
                for (output, id) in &mut self.outputs {
                    *id = Id::unique();
                    tasks.push(protocol::get_lock_surface(*id, output.clone()))
                }
                return Task::batch(tasks);
            }
            Msg::Wayland(Wayland::SessionLock(Lock::Locked)) if self.phase == Phase::AwaitAck => {
                self.phase = Phase::Locked;
                self.report(true);
                return self.reveal();
            }
            Msg::Wayland(Wayland::SessionLock(Lock::Unlocked))
                if self.phase == Phase::Releasing =>
            {
                self.phase = Phase::Idle;
                self.clear();
                if std::mem::take(&mut self.relock) || self.sleeping {
                    return self.request();
                }
                self.report(false);
                if self.report.is_none() {
                    std::process::exit(4)
                }
            }
            Msg::Wayland(Wayland::SessionLock(Lock::Finished | Lock::NotSupported)) => {
                eprintln!("合成器拒绝或结束会话锁。");
                std::process::exit(5)
            }
            Msg::Status(reading) => self.power.status = reading,
            Msg::Power(event)
                if self.phase == Phase::Locked && self.show && !self.busy && !self.sleeping =>
            {
                self.secret.zeroize();
                self.notice = "";
                let task = self.power.update(event).map(|e| Msg::Power(e).into());
                return Task::batch([task, self.reveal()]);
            }
            Msg::Key(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) if self.power.open() => {
                self.power.close();
                return self.reveal();
            }
            Msg::Key(_) | Msg::Submit if self.power.open() => (),
            Msg::Key(keyboard::Event::KeyPressed {
                key,
                text,
                modifiers,
                repeat,
                ..
            }) if self.phase == Phase::Locked && !self.busy && !self.sleeping => {
                match key {
                    Key::Named(Named::Enter) if !repeat && !self.secret.is_empty() => {
                        return self.submit();
                    }
                    Key::Named(Named::Backspace) => {
                        self.notice = "";
                        self.secret.pop();
                    }
                    Key::Named(Named::Escape) => {
                        self.clear();
                        return Task::none();
                    }
                    // Super can be inherited from the lock shortcut. Trust only
                    // composed printable text, never synthesize raw key codes.
                    _ if !modifiers.control() => {
                        if let Some(chars) = text
                            && !chars.chars().any(char::is_control)
                            && self.secret.len() + chars.len() < 512
                        {
                            if dam_greeter::password_text(&chars) {
                                self.notice = "";
                                self.secret.push_str(&chars);
                            } else {
                                self.notice = dam_greeter::INPUT_HINT;
                            }
                        }
                    }
                    _ => (),
                }
                return self.reveal();
            }
            Msg::Submit => return self.submit(),
            Msg::Verified(epoch, ok) if self.busy => {
                self.busy = false;
                if epoch == self.epoch && self.phase == Phase::Locked && !self.sleeping {
                    if ok {
                        self.phase = Phase::Releasing;
                        self.clear();
                        self.focus = None;
                        return inhibit_shortcuts(false)
                            .discard()
                            .chain(protocol::unlock())
                            .chain(Task::batch(
                                self.outputs
                                    .values()
                                    .map(|id| protocol::destroy_lock_surface(*id)),
                            ));
                    }
                    self.notice = "验证失败，请重试";
                    return self.reveal();
                }
            }
            Msg::Hide(id) if self.activity == id && !self.busy => self.clear(),
            Msg::Reveal if self.phase == Phase::Locked && !self.show && !self.sleeping => {
                return self.reveal();
            }
            _ => (),
        }
        Task::none()
    }
}
