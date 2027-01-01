#[path = "../../cosmic-shell-kit/src/glass.rs"]
mod glass;
mod island;
mod kind;
mod monitor;
mod refresh;
use kind::KINDS;
use monitor::{Monitor, Shape};
mod size;
mod status;
mod view;
use size::{Size, layout, resize_pair};
#[path = "../../cosmic-weather/src/deadline.rs"]
mod deadline;
mod weather;

use chrono::{Datelike, Local, Months, NaiveDate};
use cosmic::{
    Element,
    app::{Core, CosmicFlags, Task},
    cctk::{
        sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer},
        wayland_client::protocol::wl_output::WlOutput,
    },
    iced::{
        self, Point, Subscription,
        event::wayland::{Event as WaylandEvent, OutputEvent},
        mouse,
        platform_specific::shell::commands::layer_surface::{destroy_layer_surface, set_margin},
        runtime::platform_specific::wayland::{
            CornerRadius,
            layer_surface::{IcedMargin, IcedOutput, SctkLayerSurfaceSettings},
        },
        window::Id,
    },
    surface::{
        self,
        action::{LiveSettings, simple_layer_shell},
    },
};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::Duration};
use weather::{Forecast, RefreshState, Saved};

fn config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
}
fn save(name: &str, data: &impl Serialize) -> std::io::Result<()> {
    let dir = config().join("cosmic-desktop-widgets");
    fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
    fs::rename(tmp, dir.join(name))
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
struct Pos {
    x: i32,
    y: i32,
}
struct Flags(Option<String>);
fn command(action: &str) -> Option<(usize, bool)> {
    let (op, name) = action.split_once('-')?;
    let i = KINDS.iter().position(|k| k.name() == name)?;
    match op {
        "add" => Some((i, true)),
        "remove" => Some((i, false)),
        _ => None,
    }
}
fn read<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    let b = fs::read(config().join("cosmic-desktop-widgets").join(name)).ok()?;
    serde_json::from_slice(&b).ok()
}
fn sizes() -> [Size; KINDS.len()] {
    let saved = read::<Vec<Size>>("sizes.json").unwrap_or_default();
    std::array::from_fn(|i| KINDS[i].resolve(saved.get(i).copied().unwrap_or_default()))
}
fn visibility() -> [bool; KINDS.len()] {
    let saved = read::<Vec<bool>>("visible.json").unwrap_or_default();
    std::array::from_fn(|i| saved.get(i).copied().unwrap_or(true))
}
impl CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;
    fn action(&self) -> Option<&String> {
        self.0.as_ref()
    }
}
#[derive(Clone, Debug)]
enum Msg {
    Island(island::Action),
    Output(OutputEvent, WlOutput),
    Hover(Id, bool),
    Move(Id, Point),
    Press(Id),
    Release,
    Frame,
    Tick,
    Sample(monitor::Usage),
    Network(Box<status::Network>),
    Battery(status::Battery),
    Audio(status::audio::Audio),
    Frost(Id),
    Shape(usize, Shape),
    Refresh,
    Loaded(u64, Result<Forecast, String>),
    Month(i32),
    Remove(usize),
    Resize(usize, Size),
    Surface(surface::Action),
}
struct Drag {
    index: usize,
    grab: Point,
    origin: Pos,
    source: Id,
    pending: Option<Point>,
    moved: bool,
}
impl Drag {
    fn next_position(&mut self) -> Option<Pos> {
        let delta = self.pending.take()? - self.grab;
        Some(Pos {
            x: self.origin.x + delta.x.round() as i32,
            y: self.origin.y + delta.y.round() as i32,
        })
    }
}

struct App {
    core: Core,
    ids: [Id; KINDS.len()],
    visible: [bool; KINDS.len()],
    sizes: [Size; KINDS.len()],
    outputs: Vec<(WlOutput, (i32, i32))>,
    island: island::Island,
    island_handle: Id,
    island_inside: [bool; 2],
    monitor: Monitor,
    status: status::Readings,
    frost_pending: Option<Id>,
    pos: [Pos; KINDS.len()],
    cursor: Option<(Id, Point)>,
    drag: Option<Drag>,
    today: NaiveDate,
    month: NaiveDate,
    saved: Option<Saved>,
    refresh_state: RefreshState,
    weather_at: Option<i64>,
    request_id: u64,
}
impl App {
    fn open(&mut self) -> Task<Msg> {
        let screen = self.outputs[0].1;
        let saved = read::<Vec<Pos>>("layout.json").unwrap_or_default();
        let defaults = layout(screen, [self.sizes[0], self.sizes[1]]);
        for (i, default) in defaults.into_iter().enumerate() {
            self.pos[i] = saved
                .get(i)
                .copied()
                .unwrap_or(default)
                .clamp(screen, self.sizes[i]);
        }
        for i in 2..island::INDEX {
            self.pos[i] = saved
                .get(i)
                .copied()
                .unwrap_or_else(|| self.next_position(screen, i))
                .clamp(screen, self.sizes[i]);
        }
        self.pos[island::INDEX] = island::clamp(
            saved
                .get(island::INDEX)
                .copied()
                .unwrap_or_else(|| self.island_position(screen)),
            screen,
            island::SMALL,
        );
        Task::batch((0..KINDS.len()).map(|i| self.create(i)))
    }
    fn next_position(&self, screen: (i32, i32), index: usize) -> Pos {
        let size = self.sizes[index];
        let mut options = Vec::new();
        for i in (0..index).rev() {
            let Pos { x, y } = self.pos[i];
            options.extend([
                Pos {
                    x: x + self.sizes[i].width() + 16,
                    y,
                },
                Pos {
                    x,
                    y: y + self.sizes[i].height() + 16,
                },
                Pos {
                    x: x - size.width() - 16,
                    y,
                },
                Pos {
                    x,
                    y: y - size.height() - 16,
                },
            ]);
        }
        let fallback = Pos {
            x: screen.0 - size.width() - 32,
            y: 64,
        };
        options
            .into_iter()
            .find(|p| {
                *p == p.clamp(screen, size)
                    && (0..index).all(|i| {
                        let q = self.pos[i];
                        !self.visible[i]
                            || p.x >= q.x + self.sizes[i].width()
                            || q.x >= p.x + size.width()
                            || p.y >= q.y + self.sizes[i].height()
                            || q.y >= p.y + size.height()
                    })
            })
            .unwrap_or(fallback)
    }
    fn create(&mut self, i: usize) -> Task<Msg> {
        if !self.visible[i] || self.outputs.is_empty() {
            return Task::none();
        }
        let (output, screen) = &self.outputs[0];
        let output = output.clone();
        let id = Id::unique();
        self.ids[i] = id;
        let size = self.sizes[i];
        let kind = KINDS[i];
        let shaped = kind.shaped(size);
        let shape = self.monitor.shape;
        if shaped {
            self.frost_pending = Some(id)
        }
        let (p, (width, height), radius) = if i == island::INDEX {
            (
                self.island.origin(self.pos[i], *screen),
                self.island.dims(),
                island::RADIUS,
            )
        } else {
            self.pos[i] = self.pos[i].clamp(*screen, size);
            (self.pos[i], (size.width(), size.height()), size.radius())
        };
        // An invisible header owns the implicit grab. Its visual partner moves
        // without being remapped and only receives input below the header.
        let layer = |id, handle: bool| {
            let output = output.clone();
            let frame = i == island::INDEX && !handle;
            let pad = if frame {
                island::padding((width, height))
            } else {
                IcedMargin::default()
            };
            let dims = if frame {
                island::FRAME
            } else if handle {
                (width, island::SMALL.1)
            } else {
                (width, height)
            };
            surface::surface_task::<Msg>(simple_layer_shell::<Msg>(
                move || LiveSettings {
                    padding: Some(pad),
                    blur: (!shaped).then_some(!handle),
                    corners: (!shaped && !handle).then_some(CornerRadius {
                        top_left: radius,
                        top_right: radius,
                        bottom_left: radius,
                        bottom_right: radius,
                    }),
                },
                move || SctkLayerSurfaceSettings {
                    id,
                    namespace: format!("cosmic-desktop-{}", kind.name()),
                    input_zone: if frame {
                        Some(island::body((width, height)))
                    } else {
                        shaped.then(|| shape.input())
                    },
                    layer: Layer::Bottom,
                    anchor: Anchor::TOP | Anchor::LEFT,
                    keyboard_interactivity: KeyboardInteractivity::None,
                    output: IcedOutput::Output(output.clone()),
                    exclusive_zone: -1,
                    size: Some((Some(dims.0 as u32), Some(dims.1 as u32))),
                    margin: IcedMargin {
                        left: p.x - pad.left,
                        top: p.y - pad.top,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                None::<fn() -> Element<'static, cosmic::Action<Msg>>>,
            ))
        };
        let visual = layer(id, false);
        if i == island::INDEX {
            self.island_handle = Id::unique();
            self.island_inside = [false; 2];
            return Task::batch([visual, layer(self.island_handle, true)]);
        }
        visual
    }
    fn close_card(&self, i: usize) -> Task<Msg> {
        let close = destroy_layer_surface(self.ids[i]);
        if i == island::INDEX {
            return Task::batch([close, destroy_layer_surface(self.island_handle)]);
        }
        close
    }
    fn resize(&mut self, i: usize, size: Size) -> Task<Msg> {
        if !KINDS[i].sizes().contains(&size) || self.sizes[i] == size || self.outputs.is_empty() {
            return Task::none();
        }
        let old = self.sizes;
        self.sizes[i] = size;
        let other = if i < 2 && self.visible[1 - i] {
            let mut pos = [self.pos[0], self.pos[1]];
            resize_pair(
                &mut pos,
                [old[0], old[1]],
                [self.sizes[0], self.sizes[1]],
                self.outputs[0].1,
            );
            self.pos[i] = pos[i];
            self.place(1 - i, pos[1 - i])
        } else {
            Task::none()
        };
        let close = destroy_layer_surface(self.ids[i]);
        let open = self.create(i);
        if let Err(e) = save("sizes.json", &self.sizes).and_then(|_| save("layout.json", &self.pos))
        {
            eprintln!("尺寸保存失败 {e}")
        }
        Task::batch([close, open, other])
    }
    fn show(&mut self, i: usize, enabled: bool) -> Task<Msg> {
        let was_visible = self.visible[i];
        if i == island::INDEX && enabled != was_visible {
            self.island = if enabled {
                island::Island::restore()
            } else {
                Default::default()
            }
        }
        if KINDS[i] == kind::Kind::Monitor && enabled && !was_visible {
            self.monitor.usage = monitor::Usage::default();
        }
        if KINDS[i] == kind::Kind::Status
            && enabled != was_visible
            && !self.island.active(island::Tab::Device)
        {
            self.status = status::Readings::default();
        }
        if i == 1 && enabled {
            self.change_day(Local::now().date_naive());
        }
        self.visible[i] = enabled;
        if let Err(e) = save("visible.json", &self.visible) {
            eprintln!("无法保存组件状态 {e}")
        }
        let finish = self.end_drag();
        let close = if was_visible && !self.outputs.is_empty() {
            self.close_card(i)
        } else {
            Task::none()
        };
        let open = self.create(i);
        let update = if i == 0 && enabled {
            self.refresh(false)
        } else {
            Task::none()
        };
        Task::batch([finish, close, open, update])
    }
    fn place(&mut self, i: usize, p: Pos) -> Task<Msg> {
        if i == island::INDEX && self.visible[i] {
            self.pos[i] = island::clamp(p, self.outputs[0].1, island::SMALL);
            return self.island_layout();
        }
        let p = p.clamp(self.outputs[0].1, self.sizes[i]);
        if !self.visible[i] || p == self.pos[i] {
            return Task::none();
        }
        self.pos[i] = p;
        set_margin(self.ids[i], p.y, 0, 0, p.x)
    }
    fn end_drag(&mut self) -> Task<Msg> {
        if let Some(d) = self.drag.take() {
            if d.index == island::INDEX {
                self.island.release();
                if d.moved && !self.outputs.is_empty() && self.visible[d.index] {
                    let p = self.island.origin(self.pos[d.index], self.outputs[0].1);
                    return set_margin(self.island_handle, p.y, 0, 0, p.x);
                }
            } else if d.source != self.ids[d.index] {
                self.cursor = None;
                return destroy_layer_surface(d.source);
            }
        }
        Task::none()
    }
    fn move_card(&mut self) -> Task<Msg> {
        // Keep the Wayland implicit pointer grab on a stationary, transparent
        // surface. All motion then refers to the same origin, even if the
        // compositor has not processed the last margin change yet.
        if let Some(d) = &mut self.drag
            && let Some(pos) = d.next_position()
        {
            let i = d.index;
            if i == island::INDEX {
                if !d.moved && pos.x.abs_diff(d.origin.x) < 5 && pos.y.abs_diff(d.origin.y) < 5 {
                    return Task::none();
                }
                d.moved = true;
                return self.move_island(pos);
            }
            let mut aligned = pos;
            for j in 0..KINDS.len() {
                if i == j || !self.visible[j] || j == island::INDEX {
                    continue;
                }
                let q = size::snap(
                    pos,
                    self.sizes[i],
                    self.pos[j],
                    self.sizes[j],
                    self.outputs[0].1,
                );
                if q.x != pos.x
                    && (aligned.x == pos.x || q.x.abs_diff(pos.x) < aligned.x.abs_diff(pos.x))
                {
                    aligned.x = q.x
                }
                if q.y != pos.y
                    && (aligned.y == pos.y || q.y.abs_diff(pos.y) < aligned.y.abs_diff(pos.y))
                {
                    aligned.y = q.y
                }
            }
            let pos = aligned;
            if self.ids[i] == d.source {
                if pos == d.origin {
                    return Task::none();
                }
                self.pos[i] = pos;
                let clear =
                    iced::platform_specific::shell::commands::blur::blur(d.source, None).discard();
                return Task::batch([clear, self.create(i)]);
            }
            return self.place(i, pos);
        }
        Task::none()
    }
    fn change_day(&mut self, today: NaiveDate) {
        if self.month == self.today.with_day(1).unwrap() {
            self.month = today.with_day(1).unwrap()
        }
        self.today = today;
    }
    fn refresh(&mut self, force: bool) -> Task<Msg> {
        if !self.visible[0] {
            return Task::none();
        }
        if let Ok(selected) = weather::selected()
            && selected.as_ref().map(|s| &s.city) != self.saved.as_ref().map(|s| &s.city)
        {
            self.saved = selected;
            self.request_id += 1;
            self.weather_at = None;
            self.refresh_state = RefreshState::Idle;
        }
        let Some(s) = &self.saved else {
            return Task::none();
        };
        if matches!(self.refresh_state, RefreshState::Loading(_)) {
            return Task::none();
        }
        let now = Local::now();
        if !force {
            if matches!(self.refresh_state, RefreshState::Failed)
                && self.weather_at.is_some_and(|at| at > now.timestamp())
            {
                return Task::none();
            }
            if let Some(expiry) = s.weather.as_ref().and_then(|f| f.expiry(now)) {
                self.weather_at = Some(expiry);
                return Task::none();
            }
        }
        self.weather_at = None;
        self.refresh_state = RefreshState::Loading(std::time::Instant::now());
        let city = s.city.clone();
        self.request_id += 1;
        let id = self.request_id;
        cosmic::task::future(async move { Msg::Loaded(id, weather::fetch(city).await) })
    }
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = Flags;
    type Message = Msg;
    const APP_ID: &'static str = "local.cosmic.DesktopWidgets";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(mut core: Core, flags: Flags) -> (Self, Task<Msg>) {
        core.set_auto_blur(Default::default());
        core.set_app_type(cosmic::core::AppType::System);
        let today = Local::now().date_naive();
        let mut app = Self {
            core,
            today,
            month: today.with_day(1).unwrap(),
            ids: std::array::from_fn(|_| Id::unique()),
            visible: visibility(),
            sizes: sizes(),
            island: island::Island::restore(),
            island_handle: Id::unique(),
            island_inside: [false; 2],
            monitor: Monitor::default(),
            status: status::Readings::default(),
            frost_pending: None,
            outputs: vec![],
            pos: Default::default(),
            cursor: None,
            drag: None,
            saved: None,
            refresh_state: RefreshState::Idle,
            weather_at: None,
            request_id: 0,
        };
        if let Some((i, enabled)) = flags.0.as_deref().and_then(command) {
            app.visible[i] = enabled;
            if let Err(e) = save("visible.json", &app.visible) {
                eprintln!("无法保存组件状态 {e}")
            }
        }
        app.monitor.shape = read("shape.json").unwrap_or_default();
        let task = app.refresh(false);
        (app, task)
    }
    fn subscription(&self) -> Subscription<Msg> {
        let events = iced::event::listen_with(|e, status, id| match e {
            iced::Event::PlatformSpecific(iced::event::PlatformSpecific::Wayland(
                WaylandEvent::Output(event, out),
            )) => Some(Msg::Output(event, out)),
            iced::Event::Mouse(mouse::Event::CursorEntered) => Some(Msg::Hover(id, true)),
            iced::Event::Mouse(mouse::Event::CursorLeft) => Some(Msg::Hover(id, false)),
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Some(Msg::Move(id, position))
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if status == iced::event::Status::Ignored =>
            {
                Some(Msg::Press(id))
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Msg::Release)
            }
            _ => None,
        });
        let mut streams = vec![events];
        if self.visible[0] || self.visible[1] {
            streams.push(Subscription::run_with(config(), deadline::files).map(|_| Msg::Tick));
            let calendar = self.visible[1]
                .then(|| weather::midnight(self.today))
                .flatten();
            let weather = self.weather_at.filter(|_| self.visible[0]);
            if let Some(at) = calendar.into_iter().chain(weather).min() {
                streams.push(Subscription::run_with(at, deadline::alarm).map(|_| Msg::Tick));
            }
        }
        let hardware = self.visible[island::INDEX] && self.island.active(island::Tab::Device);
        if self.visible[island::INDEX] && !self.outputs.is_empty() {
            self.island.subscriptions(&mut streams)
        }
        if self.visible[2]
            || hardware
            || (self.visible[island::INDEX] && self.island.active(island::Tab::Apps))
        {
            streams.push(Subscription::run(monitor::watch).map(Msg::Sample))
        }
        if self.visible[3] || hardware {
            streams.push(Subscription::run(status::watch).map(|s| Msg::Network(Box::new(s))));
            streams.push(Subscription::run_with(hardware, status::devices::watch));
            streams.push(Subscription::run(status::audio::watch).map(Msg::Audio));
        }
        if self.frost_pending.is_some() && self.visible[2] && !self.outputs.is_empty() {
            streams.push(iced::window::frames().map(|(id, _)| Msg::Frost(id)))
        }
        if self.drag.is_some() {
            streams.push(iced::time::every(Duration::from_millis(16)).map(|_| Msg::Frame))
        }
        Subscription::batch(streams)
    }
    fn dbus_activation(&mut self, msg: cosmic::dbus_activation::Message) -> Task<Msg> {
        if let cosmic::dbus_activation::Details::ActivateAction { action, .. } = msg.msg
            && let Some((i, enabled)) = command(&action)
        {
            return self.show(i, enabled);
        }
        Task::none()
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Island(event) => return self.island_event(event),
            Msg::Frost(id) => {
                if self.frost_pending == Some(id) {
                    self.frost_pending = None;
                    return iced::platform_specific::shell::commands::blur::blur(
                        id,
                        Some(self.monitor.shape.input()),
                    )
                    .discard();
                }
            }
            Msg::Sample(usage) => self.monitor.usage = usage,
            Msg::Network(net) => self.status.stats.network = *net,
            Msg::Battery(battery) => self.status.stats.battery = battery,
            Msg::Audio(audio) => self.status.audio = audio,
            Msg::Shape(i, shape) => {
                if KINDS[i].shaped(self.sizes[i]) && shape != self.monitor.shape {
                    self.monitor.shape = shape;
                    if let Err(e) = save("shape.json", &shape) {
                        eprintln!("无法保存监控外形 {e}")
                    }
                    return self.show(i, true);
                }
            }
            Msg::Surface(action) => return surface::surface_task(action),
            Msg::Resize(i, size) => return self.resize(i, size),
            Msg::Remove(i) => return self.show(i, false),
            Msg::Output(event, out) => {
                let size = match event {
                    OutputEvent::Created(info) => info.and_then(|v| v.logical_size),
                    OutputEvent::InfoUpdate(info) => info.logical_size,
                    OutputEvent::Removed => {
                        let active = self.outputs.first().is_some_and(|o| o.0 == out);
                        self.outputs.retain(|o| o.0 != out);
                        if active {
                            let finish = self.end_drag();
                            let close = Task::batch(
                                self.ids
                                    .into_iter()
                                    .enumerate()
                                    .filter(|(i, _)| self.visible[*i])
                                    .map(|(i, _)| self.close_card(i)),
                            );
                            if self.outputs.is_empty() {
                                return Task::batch([finish, close]);
                            }
                            return Task::batch([finish, close, self.open()]);
                        }
                        return Task::none();
                    }
                };
                if let Some(size) = size {
                    if let Some(i) = self.outputs.iter().position(|o| o.0 == out) {
                        self.outputs[i].1 = size;
                        if i == 0 {
                            return Task::batch(
                                (0..KINDS.len()).map(|i| self.place(i, self.pos[i])),
                            );
                        }
                    } else {
                        self.outputs.push((out, size));
                        if self.outputs.len() == 1 {
                            return self.open();
                        }
                    }
                }
            }
            Msg::Hover(id, entered) => {
                if id == self.ids[island::INDEX] || id == self.island_handle {
                    // Iced can deliver the two surfaces' enter/leave pair in either order.
                    self.island_inside[usize::from(id == self.island_handle)] = entered;
                    return self.island.hover(self.island_inside.contains(&true));
                }
            }
            Msg::Move(id, p) => {
                self.cursor = Some((id, p));
                if let Some(d) = &mut self.drag
                    && d.source == id
                {
                    d.pending = Some(p)
                }
            }
            Msg::Press(id) => {
                if let Some((surface, grab)) = self.cursor
                    && id == surface
                    && let Some(index) = if id == self.island_handle {
                        Some(island::INDEX)
                    } else {
                        self.ids[..island::INDEX].iter().position(|s| *s == id)
                    }
                {
                    if index == island::INDEX {
                        self.island.grab(grab);
                    }
                    self.drag = Some(Drag {
                        moved: false,
                        index,
                        grab,
                        origin: if index == island::INDEX {
                            self.island.origin(self.pos[index], self.outputs[0].1)
                        } else {
                            self.pos[index]
                        },
                        source: id,
                        pending: None,
                    })
                }
            }
            Msg::Frame => return self.move_card(),
            Msg::Release if self.drag.is_some() => {
                let task = self.move_card();
                let island = self
                    .drag
                    .as_ref()
                    .filter(|d| d.index == island::INDEX)
                    .map(|d| d.moved);
                let click = self.island.click();
                let finish = self.end_drag();
                let hover = if island.is_some() {
                    self.island.hover(self.island_inside.contains(&true))
                } else {
                    Task::none()
                };
                if island == Some(false) {
                    return Task::batch([
                        hover,
                        click.map_or_else(Task::none, |event| self.island_event(event)),
                    ]);
                }
                if let Err(e) = save("layout.json", &self.pos) {
                    eprintln!("布局保存失败 {e}")
                }
                return Task::batch([task, finish, hover]);
            }
            Msg::Release => {}
            Msg::Tick => {
                self.change_day(Local::now().date_naive());
                return self.refresh(false);
            }
            Msg::Refresh => return self.refresh(true),
            Msg::Loaded(id, result) => {
                if id != self.request_id {
                    return Task::none();
                }
                let now = Local::now();
                self.weather_at = Some(now.timestamp() + 900);
                match result {
                    Ok(f) => {
                        self.refresh_state = RefreshState::Idle;
                        if let Some(s) = &mut self.saved {
                            self.weather_at = f.expiry(now).or(self.weather_at);
                            s.weather = Some(f);
                            if let Err(e) = save("weather.json", s) {
                                eprintln!("天气缓存失败 {e}")
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("天气刷新失败 {e}");
                        self.refresh_state = RefreshState::Failed;
                    }
                }
            }
            Msg::Month(step) => {
                self.month = match step {
                    -1 => self.month.checked_sub_months(Months::new(1)),
                    1 => self.month.checked_add_months(Months::new(1)),
                    _ => self.today.with_day(1),
                }
                .unwrap_or(self.month)
            }
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        cosmic::widget::Space::new().into()
    }
    fn view_window(&self, id: Id) -> Element<'_, Msg> {
        if !self.ids.contains(&id) && id != self.island_handle {
            return self.view();
        }
        view::card(self, id)
    }
}
fn main() -> iced::Result {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let action = match args.as_slice() {
        [] => None,
        [op, kind]
            if matches!(op.as_str(), "--add" | "--remove")
                && KINDS.iter().any(|k| k.name() == kind) =>
        {
            Some(format!("{}-{kind}", &op[2..]))
        }
        _ => {
            eprintln!(
                "cosmic-desktop-widgets [--add|--remove weather|calendar|monitor|status|island]"
            );
            std::process::exit(2)
        }
    };
    cosmic::app::run_single_instance::<App>(
        cosmic::app::Settings::default()
            .no_main_window(true)
            .exit_on_close(false),
        Flags(action),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_consumes_each_offset_once() {
        let mut drag = Drag {
            index: 1,
            moved: false,
            grab: Point::new(12., 36.),
            origin: Pos { x: 10, y: 50 },
            source: Id::unique(),
            pending: Some(Point::new(35., 12.)),
        };
        let p = drag.next_position().unwrap();
        assert_eq!(p, Pos { x: 33, y: 26 });
        assert_eq!(drag.next_position(), None);
        drag.pending = Some(drag.grab);
        assert_eq!(drag.next_position(), Some(drag.origin));
    }
    #[test]
    fn layout_remains_visible_after_resize() {
        for size in Size::ALL {
            let pos = Pos { x: 2000, y: -30 }.clamp((1280, 720), size);
            assert_eq!(
                pos,
                Pos {
                    x: 1280 - size.width(),
                    y: 0
                }
            );
            assert_eq!(pos.clamp((240, 200), size), Pos::default());
        }
        let positions = layout((1560, 960), [Size::Medium; 2]);
        assert!(positions[0].y + Size::Medium.height() < positions[1].y);
        let short = layout((1280, 720), [Size::Medium; 2]);
        assert!(short[1].x + Size::Medium.width() < short[0].x);
        let saved = serde_json::to_vec(&short).unwrap();
        assert_eq!(serde_json::from_slice::<[Pos; 2]>(&saved).unwrap(), short);
    }
}
