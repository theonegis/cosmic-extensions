// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

mod backend;
mod desktop_info;
mod panel;
mod switcher;
mod utils;
mod view;

use backend::{Cmd, Event, Handle, ToplevelInfo};
use clap::Parser;
use cosmic::app::{Application, CosmicFlags};
use cosmic::cctk::cosmic_protocols::toplevel_info::v1::client::zcosmic_toplevel_handle_v1::State;
use cosmic::cctk::sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
use cosmic::cctk::wayland_client::{Connection, Proxy, protocol::wl_output::WlOutput};
use cosmic::dbus_activation;
use cosmic::iced::event::wayland::{Event as WaylandEvent, LayerEvent, OutputEvent};
use cosmic::iced::keyboard::{Event as Keyboard, Key, Modifiers, key::Named};
use cosmic::iced::platform_specific::shell::commands::layer_surface::destroy_layer_surface;
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::{
    IcedOutput, SctkLayerSurfaceSettings,
};
use cosmic::iced::{self, Subscription, Task, window::Id};
use cosmic::widget::rectangle_tracker::{self, RectangleTracker, RectangleUpdate};
use desktop_info::DesktopInfo;
use std::collections::HashMap;
use switcher::{Action, Mode, Release};

#[derive(Parser)]
#[command(version, about, group(clap::ArgGroup::new("command").args(["apps","windows","commit","cancel"])))]
struct Args {
    /// Group windows by application and show icons.
    #[arg(long)]
    apps: bool,
    /// Show individual live window previews.
    #[arg(long)]
    windows: bool,
    /// Cycle backwards.
    #[arg(long, requires = "command", conflicts_with_all = ["commit","cancel"])]
    reverse: bool,
    /// Wait for an explicit --commit from input-remapper.
    #[arg(long, requires = "apps")]
    mapped: bool,
    /// Keep previews open for mouse/Enter selection or Escape.
    #[arg(long, requires = "windows")]
    manual: bool,
    /// Confirm a mapped Super+Tab session.
    #[arg(long)]
    commit: bool,
    /// Dismiss without switching.
    #[arg(long)]
    cancel: bool,
}

#[derive(Clone, Debug)]
struct Request(String);
impl From<Args> for Request {
    fn from(args: Args) -> Self {
        let base = if args.manual {
            "manual"
        } else if args.mapped {
            "mapped"
        } else if args.apps {
            "apps"
        } else if args.windows {
            "windows"
        } else if args.commit {
            "commit"
        } else if args.cancel {
            "cancel"
        } else {
            "daemon"
        };
        Self(format!("{base}{}", if args.reverse { "-prev" } else { "" }))
    }
}
impl CosmicFlags for Request {
    type SubCommand = String;
    type Args = Vec<String>;
    fn action(&self) -> Option<&String> {
        Some(&self.0)
    }
}

#[derive(Debug, Clone)]
enum Msg {
    Platform(WaylandEvent),
    Panel(Id, RectangleUpdate<()>),
    Backend(Event),
    Icons(u64, HashMap<String, DesktopInfo>),
    Modifiers(Id, Modifiers),
    CheckRelease(Id),
    MappedCommit(Mode),
    Ready,
    Step(bool),
    Select(Handle),
    Confirm,
    Cancel,
}

struct Window {
    handle: Handle,
    info: ToplevelInfo,
    image: Option<backend::CaptureImage>,
}

struct Session {
    surface: Id,
    tracker: Option<RectangleTracker<()>>,
    panel_opacity: Option<f32>,
    held: bool,
    output: WlOutput,
    mode: Mode,
    release: Release,
    order: Vec<Handle>,
    selected: usize,
    width: i32,
}
impl Session {
    fn page(&self) -> std::ops::Range<usize> {
        let pitch = if self.mode == Mode::Apps { 112 } else { 300 };
        let capacity = ((self.width - 64) / pitch).clamp(1, 9) as usize;
        switcher::page(self.selected, self.order.len(), capacity)
    }
}

#[derive(Default)]
struct App {
    core: cosmic::app::Core,
    conn: Option<Connection>,
    outputs: Vec<(WlOutput, i32)>,
    sender: Option<calloop::channel::Sender<Cmd>>,
    windows: Vec<Window>, // MRU first, independent of the visible session snapshot
    icon_generation: u64,
    icons: HashMap<String, DesktopInfo>,
    session: Option<Session>,
    capturing: Vec<Handle>,
    ready: bool,
    pending: Vec<Action>,
}

type Effect = Task<cosmic::Action<Msg>>;

impl App {
    fn send(&self, cmd: Cmd) {
        if let Some(sender) = &self.sender {
            if sender.send(cmd).is_err() {
                log::error!("Wayland backend stopped");
            }
        }
    }

    fn captures(&mut self) {
        let wanted = match &self.session {
            Some(s) if s.mode == Mode::Windows => s.order[s.page()].to_vec(),
            _ => vec![],
        };
        if self.capturing == wanted {
            return;
        }
        for w in &mut self.windows {
            if !wanted.contains(&w.handle) {
                w.image = None;
            }
        }
        self.send(Cmd::CaptureFilter(wanted.clone()));
        self.capturing = wanted;
    }

    fn hide(&mut self) -> Effect {
        let Some(session) = self.session.take() else {
            return Task::none();
        };
        log::info!("Dismissed {:?}", session.mode);
        self.captures();
        destroy_layer_surface(session.surface)
    }

    fn step(&mut self, reverse: bool) {
        if let Some(s) = &mut self.session {
            s.selected = switcher::cycle(s.selected, s.order.len(), reverse);
            log::info!("Selected index {}", s.selected);
            self.captures();
        }
    }

    fn order(&self, mode: Mode) -> Vec<Handle> {
        switcher::order(
            self.windows
                .iter()
                .map(|w| (w.handle.clone(), w.info.app_id.as_str())),
            mode,
        )
    }

    fn refresh_icons(&mut self) -> Effect {
        self.icon_generation += 1;
        let generation = self.icon_generation;
        let ids = self.windows.iter().map(|w| w.info.app_id.clone()).collect();
        let theme = cosmic::icon_theme::default();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    desktop_info::lookup(ids, &desktop_info::current_theme(theme))
                })
                .await
            },
            move |result| cosmic::Action::App(Msg::Icons(generation, result.unwrap_or_default())),
        )
    }

    fn request(&mut self, action: Action) -> Effect {
        if action == Action::Daemon {
            return Task::none();
        }
        if !self.ready {
            self.pending.push(action);
            return Task::none();
        }
        let (mode, reverse, release) = match action {
            Action::Cycle {
                mode,
                reverse,
                release,
            } => (mode, reverse, release),
            Action::Cancel => return self.hide(),
            Action::Commit(mode)
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.release == Release::Explicit && s.mode == mode) =>
            {
                log::info!("Confirmed {mode:?} on mapped release");
                return self.update(Msg::Confirm);
            }
            _ => return Task::none(),
        };
        if let Some(s) = &self.session {
            if s.mode == mode {
                self.step(reverse);
            }
            return Task::none();
        }
        let Some(first) = self.windows.first() else {
            return Task::none();
        };
        let Some((output, width)) = self
            .outputs
            .iter()
            .find(|(o, _)| first.info.output.contains(o))
            .or_else(|| self.outputs.first())
            .cloned()
        else {
            return Task::none();
        };
        let order = self.order(mode);
        let selected = switcher::cycle(0, order.len(), reverse);
        let id = Id::unique();
        log::info!(
            "Opening {mode:?} ({release:?}) with {} entries",
            order.len()
        );
        self.session = Some(Session {
            surface: id,
            tracker: None,
            panel_opacity: panel::opacity(),
            held: false,
            output: output.clone(),
            width,
            mode,
            release,
            order,
            selected,
        });
        self.captures();
        let show = cosmic::surface::surface_task::<Msg>(
            cosmic::surface::action::simple_layer_shell::<Msg>(
                || cosmic::surface::action::LiveSettings {
                    padding: Some(Default::default()),
                    corners: Some(Default::default()),
                    blur: None,
                },
                move || SctkLayerSurfaceSettings {
                    id,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    namespace: "cosmic-switcher".into(),
                    layer: Layer::Overlay,
                    size: Some((None, None)),
                    output: IcedOutput::Output(output.clone()),
                    anchor: Anchor::all(),
                    ..Default::default()
                },
                None::<fn() -> cosmic::Element<'static, cosmic::Action<Msg>>>,
            ),
        );
        Task::batch([show, self.refresh_icons()])
    }

    fn backend(&mut self, event: Event) -> Effect {
        match event {
            Event::CmdSender(tx) => self.sender = Some(tx),
            Event::Ready => {
                // cosmic-comp may defer the initial toplevel batch to its next frame.
                return Task::perform(
                    async { tokio::time::sleep(std::time::Duration::from_millis(120)).await },
                    |_| cosmic::Action::App(Msg::Ready),
                );
            }
            Event::NewToplevel(handle, info) | Event::UpdateToplevel(handle, info) => {
                let app_id = info.app_id.clone();
                let active = info.state.contains(&State::Activated);
                let pos = self.windows.iter().position(|w| w.handle == handle);
                let image = pos.and_then(|i| self.windows.remove(i).image);
                let idx = if active {
                    0
                } else {
                    pos.unwrap_or(self.windows.len())
                };
                self.windows.insert(
                    idx,
                    Window {
                        handle,
                        info,
                        image,
                    },
                );
                if !self.icons.contains_key(&app_id) {
                    self.icons.insert(app_id.clone(), DesktopInfo::default());
                    return self.refresh_icons();
                }
            }
            Event::CloseToplevel(handle) => {
                self.windows.retain(|w| w.handle != handle);
                if let Some(s) = &self.session {
                    let order = self.order(s.mode);
                    if order.is_empty() {
                        return self.hide();
                    }
                    let s = self.session.as_mut().unwrap();
                    s.selected = order
                        .iter()
                        .position(|h| h == &s.order[s.selected])
                        .unwrap_or(s.selected.min(order.len() - 1));
                    s.order = order;
                    self.captures();
                }
            }
            Event::ToplevelCapture(handle, image) => {
                if self.capturing.contains(&handle)
                    && let Some(w) = self.windows.iter_mut().find(|w| w.handle == handle)
                {
                    if w.image.is_none() {
                        log::debug!("Received preview {}x{}", image.width, image.height);
                    }
                    w.image = Some(image);
                }
            }
        }
        Task::none()
    }
}

impl Application for App {
    type Message = Msg;
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = Request;
    const APP_ID: &'static str = "local.cosmic.Switcher";

    fn init(mut core: cosmic::app::Core, flags: Request) -> (Self, Effect) {
        core.set_app_type(cosmic::core::AppType::System);
        // Our layer spans the output. Only blur the measured panel below.
        core.set_auto_blur(Default::default());
        let mut app = Self {
            core,
            ..Default::default()
        };
        let task = app.request(Action::parse(&flags.0).unwrap());
        (app, task)
    }
    fn core(&self) -> &cosmic::app::Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut cosmic::app::Core {
        &mut self.core
    }
    fn on_close_requested(&self, _: Id) -> Option<Msg> {
        None
    }
    fn dbus_activation(&mut self, msg: dbus_activation::Message) -> Effect {
        if let dbus_activation::Details::ActivateAction { action, .. } = msg.msg
            && let Some(a) = Action::parse(&action)
        {
            return self.request(a);
        }
        Task::none()
    }
    fn update(&mut self, msg: Msg) -> Effect {
        match msg {
            Msg::Panel(id, update) => {
                let Some(s) = self.session.as_mut().filter(|s| s.surface == id) else {
                    return Task::none();
                };
                match update {
                    RectangleUpdate::Init(tracker) => s.tracker = Some(tracker),
                    RectangleUpdate::Rectangle(((), bounds)) => {
                        return iced::platform_specific::shell::commands::blur::blur(
                            id,
                            Some(view::frost_region(bounds)),
                        )
                        .discard();
                    }
                }
            }
            Msg::Platform(WaylandEvent::Output(event, out)) => {
                if self.conn.is_none()
                    && let Some(backend) = out.backend().upgrade()
                {
                    self.conn = Some(Connection::from_backend(backend));
                }
                match event {
                    OutputEvent::Created(info) => self
                        .outputs
                        .push((out, info.and_then(|i| i.logical_size).map_or(1024, |s| s.0))),
                    OutputEvent::InfoUpdate(info) => {
                        if let Some((width, _)) = info.logical_size {
                            if let Some(entry) = self.outputs.iter_mut().find(|(o, _)| *o == out) {
                                entry.1 = width;
                            }
                            if let Some(s) = &mut self.session
                                && s.output == out
                            {
                                s.width = width;
                                self.captures();
                            }
                        }
                    }
                    OutputEvent::Removed => {
                        self.outputs.retain(|(o, _)| *o != out);
                        if self.session.as_ref().is_some_and(|s| s.output == out) {
                            return self.hide();
                        }
                    }
                }
            }
            Msg::Platform(WaylandEvent::Layer(LayerEvent::Done, _, id))
                if self.session.as_ref().is_some_and(|s| s.surface == id) =>
            {
                self.session = None;
                self.captures();
            }
            Msg::Platform(_) => {}
            Msg::Ready => {
                self.ready = true;
                log::info!("Ready with {} windows", self.windows.len());
                return Task::batch(
                    std::mem::take(&mut self.pending)
                        .into_iter()
                        .map(|a| self.request(a)),
                );
            }
            Msg::Backend(evt) => return self.backend(evt),
            Msg::Icons(generation, icons) => {
                if generation == self.icon_generation {
                    self.icons = icons;
                }
            }
            Msg::MappedCommit(mode) => return self.request(Action::Commit(mode)),
            Msg::Modifiers(id, mods) => {
                let Some(s) = &mut self.session else {
                    return Task::none();
                };
                if s.surface != id || s.release != Release::Modifier {
                    return Task::none();
                }
                let held = match s.mode {
                    Mode::Apps => mods.logo(),
                    Mode::Windows => mods.alt(),
                };
                if held {
                    s.held = true;
                } else if s.held {
                    return self.update(Msg::Confirm);
                } else {
                    // Keyboard enter can precede the compositor's actual modifiers.
                    // A tap already released before focus must still commit.
                    return Task::perform(
                        async {
                            tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                        },
                        move |_| cosmic::Action::App(Msg::CheckRelease(id)),
                    );
                }
            }
            Msg::CheckRelease(id) => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.surface == id && s.release == Release::Modifier && !s.held)
                {
                    return self.update(Msg::Confirm);
                }
            }
            Msg::Step(back) => self.step(back),
            Msg::Cancel => return self.hide(),
            Msg::Confirm => {
                if let Some(s) = &self.session {
                    return self.update(Msg::Select(s.order[s.selected].clone()));
                }
            }
            Msg::Select(h) => {
                if self.session.as_ref().is_some_and(|s| s.order.contains(&h)) {
                    log::debug!("Activating window");
                    self.send(Cmd::ActivateToplevel(h));
                    return self.hide();
                }
            }
        }
        Task::none()
    }
    fn subscription(&self) -> Subscription<Msg> {
        let events = iced::event::listen_with(|event, _, id| match event {
            iced::Event::PlatformSpecific(iced::event::PlatformSpecific::Wayland(
                e @ (WaylandEvent::Output(..) | WaylandEvent::Layer(..)),
            )) => Some(Msg::Platform(e)),
            // Some compositors deliver remapped keys to the exclusive overlay.
            iced::Event::Keyboard(Keyboard::KeyPressed {
                physical_key: iced::keyboard::key::Physical::Code(code),
                modifiers,
                ..
            }) if matches!(
                code,
                iced::keyboard::key::Code::F15
                    | iced::keyboard::key::Code::F16
                    | iced::keyboard::key::Code::F17
                    | iced::keyboard::key::Code::F18
            ) =>
            {
                Some(match code {
                    iced::keyboard::key::Code::F15 => Msg::MappedCommit(Mode::Windows),
                    iced::keyboard::key::Code::F16 => Msg::MappedCommit(Mode::Apps),
                    _ => Msg::Step(modifiers.shift()),
                })
            }
            iced::Event::Keyboard(Keyboard::KeyPressed {
                key: Key::Named(key),
                modifiers,
                ..
            }) => match key {
                Named::ArrowLeft | Named::ArrowUp => Some(Msg::Step(true)),
                Named::ArrowRight | Named::ArrowDown => Some(Msg::Step(false)),
                Named::F15 => Some(Msg::MappedCommit(Mode::Windows)),
                Named::F16 => Some(Msg::MappedCommit(Mode::Apps)),
                Named::Tab => Some(Msg::Step(modifiers.shift())),
                Named::Escape => Some(Msg::Cancel),
                Named::Enter => Some(Msg::Confirm),
                _ => None,
            },
            iced::Event::Keyboard(Keyboard::ModifiersChanged(m)) => Some(Msg::Modifiers(id, m)),
            _ => None,
        });
        let events = if let Some(session) = &self.session
            && session.panel_opacity.is_some()
        {
            // Scope deduplication to this overlay, even for identical consecutive layouts.
            let bounds = rectangle_tracker::subscription(session.surface)
                .map(|(id, update)| Msg::Panel(id, update));
            Subscription::batch([events, bounds])
        } else {
            events
        };
        if let Some(conn) = &self.conn {
            Subscription::batch([
                events,
                backend::subscription(conn.clone()).map(Msg::Backend),
            ])
        } else {
            events
        }
    }
    fn view(&self) -> cosmic::Element<'_, Msg> {
        unreachable!()
    }
    fn view_window(&self, id: Id) -> cosmic::Element<'_, Msg> {
        if let Some(s) = &self.session
            && s.surface == id
        {
            return view::strip(self, s);
        }
        cosmic::widget::Space::new().into()
    }
}

fn main() -> iced::Result {
    env_logger::init();
    cosmic::app::run_single_instance::<App>(
        cosmic::app::Settings::default()
            .no_main_window(true)
            .exit_on_close(false),
        Args::parse().into(),
    )
}
