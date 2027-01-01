// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

mod backend;
mod desktop_info;
mod feedback;
mod frosted_bars;
mod overview;
mod overview_bus;
mod panel;
mod switcher;
mod utils;
mod view;
mod window_state;

use backend::{Cmd, Event, Handle, ToplevelInfo};
use clap::Parser;
use cosmic::app::{Application, CosmicFlags};
use cosmic::cctk::cosmic_protocols::toplevel_info::v1::client::zcosmic_toplevel_handle_v1::State;
use cosmic::cctk::sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
use cosmic::cctk::wayland_client::{Connection, Proxy, protocol::wl_output::WlOutput};
use cosmic::dbus_activation;
use cosmic::iced::event::wayland::{Event as WaylandEvent, LayerEvent, OutputEvent};
use cosmic::iced::keyboard::{Event as Keyboard, Key, Modifiers, key::Named};
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    destroy_layer_surface, set_keyboard_interactivity, set_size,
};
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::{
    IcedOutput, SctkLayerSurfaceSettings,
};
use cosmic::iced::{self, Subscription, Task, window::Id};
use cosmic::widget::rectangle_tracker::{self, RectangleTracker, RectangleUpdate};
use desktop_info::DesktopInfo;
use std::collections::HashMap;
use std::time::Instant;
use switcher::{Action, Mode, Release};

#[derive(Parser)]
#[command(version, about, group(clap::ArgGroup::new("command").args(["apps","windows","commit","cancel","overview"])))]
struct Args {
    /// Open the workspace overview on the active display.
    #[arg(long)]
    overview: bool,
    /// Group windows by application and show icons.
    #[arg(long)]
    apps: bool,
    /// Show individual live window previews.
    #[arg(long)]
    windows: bool,
    /// Cycle backwards.
    #[arg(long, requires = "command", conflicts_with_all = ["commit","cancel","overview"])]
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
        let base = if args.overview {
            "overview"
        } else if args.manual {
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
    Overview(overview::Input),
    Visibility(bool),
    Platform(WaylandEvent),
    Panel(Id, RectangleUpdate<()>),
    Backend(Event),
    Icons(u64, HashMap<String, DesktopInfo>),
    Modifiers(Id, Modifiers),
    CheckRelease(Id, Instant),
    Drawn(Id, Instant, bool),
    Expire(Id, Instant),
    MappedStep(Mode, bool),
    MappedCommit(Mode),
    Ready,
    Step(bool),
    Select(Handle),
    Confirm,
    Cancel,
}

struct Window {
    checked: bool,
    handle: Handle,
    info: ToplevelInfo,
    image: Option<backend::CaptureImage>,
}

struct Session {
    surface: Id,
    opened: Instant,
    feedback: feedback::Feedback,
    tracker: Option<RectangleTracker<()>>,
    panel_opacity: Option<f32>,
    held: bool,
    output: WlOutput,
    mode: Mode,
    release: Release,
    order: Vec<Handle>,
    selected: usize,
    size: (i32, i32),
}
impl Session {
    fn layout(&self) -> switcher::Layout {
        switcher::layout(self.mode, self.size, self.order.len())
    }
    fn page(&self) -> std::ops::Range<usize> {
        let layout = self.layout();
        switcher::page(self.selected, self.order.len(), layout.capacity)
    }
    fn resize(&self) -> Effect {
        let (width, height) = self.layout().surface_size(self.mode, self.order.len());
        set_size(self.surface, Some(width), Some(height))
    }
    fn active(&self) -> bool {
        self.feedback.released.is_none()
    }
}

#[derive(Default)]
struct App {
    core: cosmic::app::Core,
    conn: Option<Connection>,
    outputs: Vec<(WlOutput, (i32, i32))>,
    sender: Option<calloop::channel::Sender<Cmd>>,
    windows: Vec<Window>, // MRU first, independent of the visible session snapshot
    icon_generation: u64,
    icons: HashMap<String, DesktopInfo>,
    session: Option<Session>,
    glass: Option<backend::glass::Glass>,
    overview: Option<overview::Board>,
    overview_bus: Option<zbus::Connection>,
    spaces: Vec<overview::Space>,
    bars: frosted_bars::Controller,
    capturing: backend::CaptureFilter,
    thumbnails: HashMap<overview::SpaceId, backend::CaptureImage>,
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
        let mut filter = backend::CaptureFilter::default();
        if let Some(board) = &self.overview {
            for screen in &board.screens {
                let windows = screen.visible(self);
                let size = screen.frame(windows.len());
                for w in windows {
                    if filter.windows.len() >= 24 {
                        break;
                    }
                    if filter.frames.insert(w.handle.clone(), size).is_none() {
                        filter.windows.push(w.handle.clone());
                    }
                }
                for s in screen.page(self) {
                    if !filter.workspaces.contains(&s.handle) {
                        filter.workspaces.push(s.handle.clone())
                    }
                }
            }
        } else if let Some(s) = &self.session
            && s.mode == Mode::Windows
        {
            filter.windows = s.order[s.page()].to_vec();
        }
        if self.capturing == filter {
            return;
        }
        for w in &mut self.windows {
            if !filter.windows.contains(&w.handle) {
                w.image = None;
            }
        }
        self.thumbnails
            .retain(|id, _| filter.workspaces.contains(id));
        self.send(Cmd::CaptureFilter(filter.clone()));
        self.capturing = filter;
    }

    fn hide(&mut self) -> Effect {
        if let Some(board) = self.overview.take() {
            overview_bus::notify(self, false);
            self.captures();
            return Task::batch(
                board
                    .screens
                    .into_iter()
                    .map(|s| destroy_layer_surface(s.id)),
            );
        }
        let Some(session) = self.session.take() else {
            return Task::none();
        };
        log::info!("Dismissed {:?}", session.mode);
        self.captures();
        destroy_layer_surface(session.surface)
    }

    fn step(&mut self, reverse: bool) {
        if let Some(s) = self.session.as_mut().filter(|s| s.active()) {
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

    // Keep the just-confirmed tiles visible without keeping the keyboard or
    // intercepting clicks meant for the activated application.
    fn input(id: Id, interactive: bool) -> Effect {
        use iced::runtime::{
            Action,
            platform_specific::{self, wayland},
            task,
        };
        let keyboard = if interactive {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        };
        let zone = wayland::layer_surface::Action::InputZone {
            id,
            zone: (!interactive).then(Vec::new),
        };
        Task::batch([
            set_keyboard_interactivity(id, keyboard),
            task::effect(Action::PlatformSpecific(
                platform_specific::Action::Wayland(wayland::Action::LayerSurface(zone)),
            )),
        ])
    }

    fn release(&mut self) -> Effect {
        let Some(s) = self.session.as_mut().filter(|s| s.active()) else {
            return Task::none();
        };
        let handle = s.order[s.selected].clone();
        s.feedback.released = Some(Instant::now());
        log::debug!("Activating window on {:?} release", s.mode);
        self.send(Cmd::ActivateToplevel(handle.clone()));
        // A second quick tap can beat the compositor's focus notification.
        if let Some(i) = self.windows.iter().position(|w| w.handle == handle) {
            self.windows[..=i].rotate_right(1);
        }
        self.finish_feedback()
    }

    fn finish_feedback(&mut self) -> Effect {
        let Some(s) = &self.session else {
            return Task::none();
        };
        let Some(deadline) = s.feedback.deadline() else {
            return Task::none();
        };
        let id = s.surface;
        if Instant::now() >= deadline {
            return self.hide();
        }
        // Reapply on the first draw: an early release can precede layer creation.
        Task::batch([
            Self::input(id, false),
            Task::perform(
                async move { tokio::time::sleep_until(deadline.into()).await },
                move |_| cosmic::Action::App(Msg::Expire(id, deadline)),
            ),
        ])
    }

    fn request(&mut self, action: Action) -> Effect {
        if action == Action::Daemon {
            return Task::none();
        }
        if !self.ready {
            self.pending.push(action);
            return Task::none();
        }
        if action == Action::Overview {
            return self.board();
        }
        if self.overview.is_some() {
            return self.hide();
        }
        let (mode, reverse, release) = match action {
            Action::Cycle {
                mode,
                reverse,
                release,
            } => (mode, reverse, release),
            Action::Cancel => return self.hide(),
            Action::Commit(mode)
                if self.session.as_ref().is_some_and(|s| {
                    s.active() && s.release == Release::Explicit && s.mode == mode
                }) =>
            {
                log::info!("Confirmed {mode:?} on mapped release");
                return self.release();
            }
            _ => return Task::none(),
        };
        if let Some(s) = &self.session
            && s.active()
        {
            if s.mode == mode {
                self.step(reverse);
            }
            return Task::none();
        }
        let Some(first) = self.windows.first() else {
            return Task::none();
        };
        let Some((output, size)) = self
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
        let (width, height) =
            switcher::layout(mode, size, order.len()).surface_size(mode, order.len());
        // Reuse a passive overlay on a rapid second tap. Start a fresh MRU
        // snapshot and lifetime, even when the next chord uses the other mode.
        let reuse = self.session.as_ref().is_some_and(|s| s.output == output);
        let close = if reuse { Task::none() } else { self.hide() };
        let (id, tracker) = match self.session.take() {
            Some(previous) => (previous.surface, previous.tracker),
            None => (Id::unique(), None),
        };
        log::info!(
            "Opening {mode:?} ({release:?}) with {} entries",
            order.len()
        );
        self.session = Some(Session {
            surface: id,
            tracker,
            opened: Instant::now(),
            feedback: feedback::Feedback::default(),
            panel_opacity: panel::opacity(),
            held: false,
            output: output.clone(),
            size,
            mode,
            release,
            order,
            selected,
        });
        self.captures();
        if reuse {
            return Task::batch([
                set_size(id, Some(width), Some(height)),
                Self::input(id, true),
            ]);
        }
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
                    size: Some((Some(width), Some(height))),
                    output: IcedOutput::Output(output.clone()),
                    anchor: Anchor::empty(),
                    ..Default::default()
                },
                None::<fn() -> cosmic::Element<'static, cosmic::Action<Msg>>>,
            ),
        );
        Task::batch([close, show, self.refresh_icons()])
    }

    fn backend(&mut self, event: Event) -> Effect {
        match event {
            Event::Glass(glass) => self.glass = glass,
            Event::Spaces(list) => {
                self.spaces = list;
                self.captures();
            }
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
                let was_active =
                    pos.is_some_and(|i| self.windows[i].info.state.contains(&State::Activated));
                let idx = switcher::focus_index(pos, was_active, active, self.windows.len());
                // Skip initial enumeration on service restart and additional
                // windows of the same app (including parentless dialogs).
                let known = pos.is_some_and(|i| self.windows[i].checked);
                let checked = known
                    || !self.ready
                    || self
                        .windows
                        .iter()
                        .any(|w| w.handle != handle && w.info.app_id == app_id);
                let normal = window_state::normal(&info);
                if !checked
                    && normal
                    && !info.state.contains(&State::Maximized)
                    && window_state::restore(&app_id)
                {
                    self.send(Cmd::Maximize(handle.clone()));
                }
                let image = pos.and_then(|i| self.windows.remove(i).image);
                self.windows.insert(
                    idx,
                    Window {
                        checked: checked || normal,
                        handle,
                        info,
                        image,
                    },
                );
                if self.overview.is_some() {
                    self.captures()
                }
                if !self.icons.contains_key(&app_id) {
                    self.icons.insert(app_id.clone(), DesktopInfo::default());
                    return self.refresh_icons();
                }
            }
            Event::CloseToplevel(handle) => {
                if let Some(w) = self.windows.iter().find(|w| w.handle == handle)
                    && !self
                        .windows
                        .iter()
                        .any(|other| other.handle != handle && other.info.app_id == w.info.app_id)
                {
                    window_state::save(&w.info);
                }
                self.windows.retain(|w| w.handle != handle);
                if self.overview.is_some() {
                    self.captures()
                }
                if let Some(s) = &self.session {
                    if !s.active() && s.order[s.selected] == handle {
                        return self.hide();
                    }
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
                    let resize = s.resize();
                    self.captures();
                    return resize;
                }
            }
            Event::WorkspaceCapture(id, image) => {
                if self.capturing.workspaces.contains(&id) {
                    if self.thumbnails.insert(id, image).is_none() {
                        log::debug!("Received workspace preview");
                    }
                }
            }
            Event::ToplevelCapture(handle, image) => {
                if self.capturing.windows.contains(&handle)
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
        // Only blur the measured panel, not the transparent padding.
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
    fn dbus_connection(&mut self, conn: zbus::Connection) -> Effect {
        overview_bus::connect(self, conn)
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
                    OutputEvent::Created(info) => {
                        self.outputs.push((
                            out,
                            info.and_then(|i| i.logical_size).unwrap_or((1024, 768)),
                        ));
                        if self.ready {
                            self.sync_bars();
                        }
                    }
                    OutputEvent::InfoUpdate(info) => {
                        if let Some(size) = info.logical_size {
                            if let Some(entry) = self.outputs.iter_mut().find(|(o, _)| *o == out) {
                                entry.1 = size;
                            }
                            if let Some(screen) = self
                                .overview
                                .as_mut()
                                .and_then(|b| b.screens.iter_mut().find(|s| s.out == out))
                            {
                                let resize = screen.resize(size);
                                self.captures();
                                return resize;
                            }
                            if let Some(s) = &mut self.session
                                && s.output == out
                            {
                                s.size = size;
                                let resize = s.resize();
                                self.captures();
                                return resize;
                            }
                        }
                    }
                    OutputEvent::Removed => {
                        self.outputs.retain(|(o, _)| *o != out);
                        if self.ready {
                            self.sync_bars();
                        }
                        if self
                            .overview
                            .as_ref()
                            .is_some_and(|board| board.screens.iter().any(|s| s.out == out))
                        {
                            return self.hide();
                        }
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
            Msg::Platform(WaylandEvent::Layer(LayerEvent::Done, _, id))
                if self
                    .overview
                    .as_ref()
                    .is_some_and(|board| board.screens.iter().any(|s| s.id == id)) =>
            {
                return self.hide();
            }
            Msg::Platform(_) => {}
            Msg::Ready => {
                self.ready = true;
                self.sync_bars();
                log::info!("Ready with {} windows", self.windows.len());
                return Task::batch(
                    std::mem::take(&mut self.pending)
                        .into_iter()
                        .map(|a| self.request(a)),
                );
            }
            Msg::Backend(evt) => {
                let changed = matches!(
                    evt,
                    Event::Spaces(_)
                        | Event::NewToplevel(..)
                        | Event::UpdateToplevel(..)
                        | Event::CloseToplevel(_)
                );
                let task = self.backend(evt);
                if changed && self.ready {
                    self.sync_bars();
                }
                return task;
            }
            Msg::Icons(generation, icons) => {
                if generation == self.icon_generation {
                    self.icons = icons;
                }
            }
            Msg::Drawn(id, at, content) => {
                if let Some(s) = &mut self.session
                    && s.surface == id
                    && at >= s.opened
                    && s.feedback.needs_frame(content)
                {
                    log::debug!(
                        "Drawn {:?} content={content} after {:?}",
                        s.mode,
                        s.opened.elapsed()
                    );
                    s.feedback.drawn(Instant::now(), content);
                    return self.finish_feedback();
                }
            }
            Msg::Expire(id, deadline) => {
                // Ignore timers from a previous tap or a superseded placeholder.
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.surface == id && s.feedback.deadline() == Some(deadline))
                {
                    return self.hide();
                }
            }
            Msg::MappedStep(mode, reverse) => {
                return self.request(Action::Cycle {
                    mode,
                    reverse,
                    release: Release::Explicit,
                });
            }
            Msg::MappedCommit(mode) => return self.request(Action::Commit(mode)),
            Msg::Modifiers(id, mods) => {
                let Some(s) = &mut self.session else {
                    return Task::none();
                };
                if !s.active() || s.surface != id || s.release != Release::Modifier {
                    return Task::none();
                }
                let held = match s.mode {
                    Mode::Apps => mods.logo(),
                    Mode::Windows => mods.alt(),
                };
                if held {
                    s.held = true;
                } else if s.held {
                    return self.release();
                } else {
                    let opened = s.opened;
                    // Keyboard enter can precede the compositor's actual modifiers.
                    // A tap already released before focus must still commit.
                    return Task::perform(
                        async {
                            tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                        },
                        move |_| cosmic::Action::App(Msg::CheckRelease(id, opened)),
                    );
                }
            }
            Msg::CheckRelease(id, opened) => {
                if self.session.as_ref().is_some_and(|s| {
                    s.surface == id
                        && s.opened == opened
                        && s.release == Release::Modifier
                        && !s.held
                }) {
                    return self.release();
                }
            }
            Msg::Visibility(true) if self.overview.is_none() && self.session.is_none() => {
                return self.request(Action::Overview);
            }
            Msg::Visibility(false) if self.overview.is_some() => return self.hide(),
            Msg::Visibility(_) => {}
            Msg::Overview(input) => return self.overview_input(input),
            Msg::Step(back) if self.overview.is_some() => {
                return self.overview_input(overview::Input::Step(back));
            }
            Msg::Step(back) => self.step(back),
            Msg::Cancel => return self.hide(),
            Msg::Confirm if self.overview.is_some() => {
                return self.overview_input(overview::Input::Confirm);
            }
            Msg::Confirm => {
                if let Some(s) = &self.session {
                    return self.update(Msg::Select(s.order[s.selected].clone()));
                }
            }
            Msg::Select(h) => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.active() && s.order.contains(&h))
                {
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
            iced::Event::Keyboard(Keyboard::KeyPressed {
                key: Key::Character(key),
                modifiers,
                ..
            }) if !modifiers.control() && !modifiers.alt() && !modifiers.logo() => {
                Some(Msg::Overview(overview::Input::Type(key.to_string())))
            }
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
                    iced::keyboard::key::Code::F17 => {
                        Msg::MappedStep(Mode::Windows, modifiers.shift())
                    }
                    _ => Msg::MappedStep(Mode::Apps, modifiers.shift()),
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
                Named::F17 => Some(Msg::MappedStep(Mode::Windows, modifiers.shift())),
                Named::F18 => Some(Msg::MappedStep(Mode::Apps, modifiers.shift())),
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
        // Only subscribe until the first useful draw. A permanent frame
        // subscription would drive redraws even on a static icon strip.
        let mut streams = vec![events];
        if let Some(s) = &self.session {
            let content = s.mode == Mode::Apps
                || self
                    .windows
                    .iter()
                    .any(|w| w.handle == s.order[s.selected] && w.image.is_some());
            if s.feedback.needs_frame(content) {
                streams.push(if content {
                    iced::window::frames().map(|(id, at)| Msg::Drawn(id, at, true))
                } else {
                    iced::window::frames().map(|(id, at)| Msg::Drawn(id, at, false))
                });
            }
        }
        if let Some(conn) = &self.conn {
            streams.push(backend::subscription(conn.clone()).map(Msg::Backend));
        }
        Subscription::batch(streams)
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
        if let Some(board) = &self.overview
            && let Some(screen) = board.screens.iter().find(|s| s.id == id)
        {
            return screen.view(self);
        }
        cosmic::widget::Space::new().into()
    }
}

fn main() -> iced::Result {
    env_logger::init();
    if std::env::args_os().skip(1).eq(["--restore-bars"]) {
        if let Err(err) = frosted_bars::restore() {
            eprintln!("Restore panel layout: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }
    cosmic::app::run_single_instance::<App>(
        cosmic::app::Settings::default()
            .no_main_window(true)
            .exit_on_close(false),
        Args::parse().into(),
    )
}
