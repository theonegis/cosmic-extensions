use cosmic::cctk::wayland_client::{
    Connection, Dispatch, Proxy,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output::WlOutput, wl_registry::WlRegistry},
};
use cosmic::{
    Element,
    app::{Core, Task},
    iced::{Alignment, Length, Rectangle, Subscription, window::Id},
    surface::action::{app_popup, destroy_popup},
    widget::{self as w, button, icon, text},
};
use serde::{Deserialize, Serialize};

// Ask the applet connection once. A panel that already forwards text input
// should retain its inline editor, including future upstream implementations.
struct Protocols;
impl Dispatch<WlRegistry, GlobalListContents> for Protocols {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &cosmic::cctk::wayland_client::QueueHandle<Self>,
    ) {
    }
}
fn supports_text_input(out: &WlOutput) -> bool {
    let Some(backend) = out.backend().upgrade() else {
        return false;
    };
    let conn = Connection::from_backend(backend);
    registry_queue_init::<Protocols>(&conn).is_ok_and(|(list, _)| {
        list.contents().with_list(|all| {
            all.iter()
                .any(|g| g.interface == "zwp_text_input_manager_v3")
        })
    })
}
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const INTERVAL: u64 = 90 * 60;
const PROVIDER: &str = include_str!("weather.py");
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn next_day(zone: &str, instant: jiff::Timestamp) -> Option<i64> {
    let zone = jiff::tz::TimeZone::get(zone).unwrap_or_else(|_| jiff::tz::TimeZone::system());
    Some(
        instant
            .to_zoned(zone)
            .tomorrow()
            .ok()?
            .start_of_day()
            .ok()?
            .timestamp()
            .as_second(),
    )
}

fn city_date(zone: &str, instant: jiff::Timestamp) -> String {
    let zone = jiff::tz::TimeZone::get(zone).unwrap_or_else(|_| jiff::tz::TimeZone::system());
    let date = instant.to_zoned(zone);
    let weekday =
        ["一", "二", "三", "四", "五", "六", "日"][date.weekday().to_monday_zero_offset() as usize];
    format!("{}月{}日 星期{weekday}", date.month(), date.day())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct City {
    name: String,
    area: String,
    province: String,
    country: String,
    lat: f64,
    lon: f64,
    zone: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Hour {
    time: String,
    icon: String,
    temp: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Day {
    date: String,
    icon: String,
    desc: String,
    low: i32,
    high: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Forecast {
    temp: i32,
    desc: String,
    icon: String,
    metrics: String,
    stamp: String,
    source: String,
    fetched: u64,
    hours: Vec<Hour>,
    days: Vec<Day>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Saved {
    city: City,
    weather: Option<Forecast>,
}
#[derive(Default, Serialize, Deserialize, PartialEq)]
struct Config {
    cities: Vec<Saved>,
    show_name: bool,
}
impl Config {
    fn path() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            })
            .join("cosmic-weather/cities.json")
    }
    fn load() -> std::io::Result<Self> {
        match fs::read(Self::path()) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }
    fn select(&mut self, city: City) {
        let saved = self
            .cities
            .iter()
            .position(|s| s.city == city)
            .map(|i| self.cities.remove(i))
            .unwrap_or(Saved {
                city,
                weather: None,
            });
        self.cities.insert(0, saved);
    }
}
async fn query<T: serde::de::DeserializeOwned>(op: &str, arg: String) -> Result<T, String> {
    let mut cmd = tokio::process::Command::new("/usr/bin/python3");
    cmd.args(["-I", "-c", PROVIDER, op, &arg])
        .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(45), cmd.output())
        .await
        .map_err(|_| "请求超时")?
        .map_err(|_| "无法启动 Python 3")?;
    if !out.stderr.is_empty() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    }
    if !out.status.success() {
        return Err("网络或天气服务不可用".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "天气服务返回了无法识别的数据".into())
}

mod deadline;
#[path = "../../cosmic-shell-kit/src/popup.rs"]
mod popup;

#[derive(Clone, Debug)]
enum Msg {
    Scroll(popup::Event),
    Close(Id),
    Surface(cosmic::surface::Action),
    Manage(bool),
    ManagerClosed(bool),
    PanelOutput(WlOutput),
    Name(bool),
    Input(String),
    Search,
    Found(u64, Result<Vec<City>, String>),
    Select(City),
    Remove(usize),
    Refresh,
    Tick,
    Settings,
    Weather(u64, Result<Forecast, String>),
}
struct App {
    core: Core,
    popup: Option<Id>,
    scroll: popup::Scroll,
    config: Config,
    manage: bool,
    standalone: bool,
    manager_open: bool,
    inline: Option<bool>,
    query: String,
    results: Vec<City>,
    searching: bool,
    search_id: u64,
    search_note: String,
    request_id: u64,
    busy: bool,
    retry_at: u64,
    failed: Option<String>,
    write_error: bool,
    invalid: bool,
}
impl App {
    fn persist(&mut self) {
        self.write_error = self.invalid || self.config.save().is_err();
    }
    fn active(&self) -> Option<&Saved> {
        self.config.cities.first()
    }
    fn due(&self) -> Option<u64> {
        let city = self.active()?;
        Some(if self.failed.is_some() {
            self.retry_at
        } else {
            city.weather
                .as_ref()
                .map_or(0, |f| f.fetched.saturating_add(INTERVAL))
        })
    }
    fn refresh(&mut self, force: bool) -> Task<Msg> {
        if self.standalone || self.manager_open {
            return Task::none();
        }
        let Some(saved) = self.active() else {
            return Task::none();
        };
        if self.busy || (!force && self.due().is_some_and(|at| now() < at)) {
            return Task::none();
        }
        let arg = serde_json::to_string(&saved.city).unwrap();
        self.busy = true;
        self.request_id += 1;
        let id = self.request_id;
        cosmic::task::future(async move {
            cosmic::Action::App(Msg::Weather(id, query("forecast", arg).await))
        })
    }
    fn reset_search(&mut self) {
        self.search_id += 1;
        self.searching = false;
        self.results.clear();
        self.search_note.clear();
    }
    fn changed(&mut self) -> Task<Msg> {
        self.request_id += 1;
        self.busy = false;
        self.failed = None;
        self.persist();
        self.refresh(false)
    }
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = bool;
    type Message = Msg;
    const APP_ID: &'static str = "io.github.CosmicWeather";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(core: Core, standalone: bool) -> (Self, Task<Msg>) {
        let loaded = Config::load();
        let invalid = loaded.is_err();
        let mut app = Self {
            core,
            popup: None,
            scroll: Default::default(),
            config: loaded.unwrap_or_default(),
            manage: standalone,
            standalone,
            manager_open: false,
            inline: None,
            query: String::new(),
            results: vec![],
            searching: false,
            search_id: 0,
            search_note: String::new(),
            request_id: 0,
            busy: false,
            retry_at: 0,
            failed: None,
            write_error: invalid,
            invalid,
        };
        if standalone {
            use cosmic::ApplicationExt;
            app.set_header_title("天气".into());
            if let Some(id) = app.core.main_window_id() {
                let title = app.set_window_title("天气 · 管理城市".into(), id);
                return (app, title);
            }
        }
        let task = app.refresh(false);
        (app, task)
    }
    fn subscription(&self) -> Subscription<Msg> {
        use cosmic::iced::{
            self,
            event::{PlatformSpecific, wayland::Event as WaylandEvent},
        };
        if self.standalone {
            return Subscription::none();
        }
        let mut streams = Vec::new();
        if self.inline.is_none() {
            streams.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::PlatformSpecific(PlatformSpecific::Wayland(WaylandEvent::Output(
                    _,
                    out,
                ))) => Some(Msg::PanelOutput(out)),
                _ => None,
            }));
        }
        if !self.manager_open {
            let root = Config::path()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .to_owned();
            streams.push(Subscription::run_with(root, deadline::files).map(|_| Msg::Settings));
            let expiry = self.due().filter(|_| !self.busy).map(|at| at as i64);
            let midnight = self
                .active()
                .filter(|_| self.popup.is_some() && !self.manage)
                .and_then(|s| next_day(&s.city.zone, jiff::Timestamp::now()));
            if let Some(at) = expiry.into_iter().chain(midnight).min() {
                streams.push(Subscription::run_with(at, deadline::alarm).map(|_| Msg::Tick));
            }
        }
        Subscription::batch(streams)
    }
    fn on_close_requested(&self, id: Id) -> Option<Msg> {
        Some(Msg::Close(id))
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Scroll(event) => return self.scroll.update(event),
            Msg::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(a),
                ));
            }
            Msg::Close(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.scroll = Default::default();
                }
            }
            Msg::Name(value) => {
                self.config.show_name = value;
                self.persist();
            }
            Msg::PanelOutput(out) if self.inline.is_none() => {
                self.inline = Some(supports_text_input(&out))
            }
            Msg::Manage(true) if self.host_manager() => {
                if self.manager_open {
                    return Task::none();
                }
                // Only one writer owns cities.json. Any in-flight forecast is now stale.
                self.manager_open = true;
                self.request_id += 1;
                self.busy = false;
                let child = cosmic::task::future(async {
                    let ok = match std::env::current_exe() {
                        Ok(path) => tokio::process::Command::new(path)
                            .arg("--cities")
                            .env_remove("WAYLAND_SOCKET")
                            .env_remove("X_PRIVILEGED_WAYLAND_SOCKET")
                            .kill_on_drop(true)
                            .status()
                            .await
                            .is_ok_and(|s| s.success()),
                        Err(_) => false,
                    };
                    cosmic::Action::App(Msg::ManagerClosed(ok))
                });
                if let Some(id) = self.popup.take() {
                    return Task::batch([
                        child,
                        cosmic::task::message(cosmic::Action::Cosmic(
                            cosmic::app::Action::Surface(destroy_popup(id)),
                        )),
                    ]);
                }
                return child;
            }
            Msg::ManagerClosed(ok) => {
                self.manager_open = false;
                if !ok {
                    self.inline = Some(true);
                }
                match Config::load() {
                    Ok(settings) => {
                        self.config = settings;
                        self.invalid = false;
                        self.write_error = false;
                        self.failed = None;
                        return self.refresh(false);
                    }
                    Err(_) => {
                        self.invalid = true;
                        self.write_error = true;
                    }
                }
            }
            Msg::Manage(false) if self.standalone => return cosmic::iced::exit(),
            Msg::Manage(on) => {
                self.manage = on;
                self.reset_search();
                self.query.clear();
            }
            Msg::Input(q) => {
                self.reset_search();
                self.query = q;
            }
            Msg::Search => {
                let q = self.query.trim().to_owned();
                if q.is_empty() || self.searching {
                    return Task::none();
                }
                self.reset_search();
                if q.chars().count() > 80 {
                    self.search_note = "城市名称过长".into();
                    return Task::none();
                }
                self.searching = true;
                let id = self.search_id;
                return cosmic::task::future(async move {
                    cosmic::Action::App(Msg::Found(id, query("search", q).await))
                });
            }
            Msg::Found(id, r) if id == self.search_id => {
                self.searching = false;
                match r {
                    Ok(cities) if cities.is_empty() => {
                        self.search_note = "没有找到城市，请尝试其他名称或拼音".into()
                    }
                    Ok(cities) => self.results = cities,
                    Err(e) => self.search_note = e,
                }
            }
            Msg::Select(city) => {
                self.config.select(city);
                if self.standalone {
                    self.persist();
                    return if self.write_error {
                        Task::none()
                    } else {
                        cosmic::iced::exit()
                    };
                }
                self.manage = false;
                self.reset_search();
                self.query.clear();
                return self.changed();
            }
            Msg::Remove(i) if i < self.config.cities.len() => {
                self.config.cities.remove(i);
                if i == 0 {
                    return self.changed();
                }
                self.persist()
            }
            Msg::Refresh => return self.refresh(true),
            Msg::Tick => return self.refresh(false),
            Msg::Settings if !self.manager_open && !self.write_error => {
                if let Ok(config) = Config::load()
                    && config != self.config
                {
                    self.invalid = false;
                    self.config = config;
                    self.request_id += 1;
                    self.busy = false;
                    self.failed = None;
                    return self.refresh(false);
                }
            }
            Msg::Weather(id, r) if id == self.request_id => {
                self.busy = false;
                match r {
                    Ok(f) => {
                        self.failed = None;
                        if let Some(s) = self.config.cities.first_mut() {
                            s.weather = Some(f);
                            self.persist()
                        }
                    }
                    Err(e) => {
                        self.retry_at = now() + 900;
                        self.failed = Some(e);
                    }
                }
            }
            _ => {}
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        if self.standalone {
            return w::container(self.scroll.list(
                0,
                w::container(self.content()).center_x(Length::Fill),
                Length::Fill,
            ))
            .center_x(Length::Fill)
            .into();
        }
        let ctx = &self.core.applet;
        let city = self.active();
        let f = city.and_then(|s| s.weather.as_ref());
        let (size, _) = ctx.suggested_size(true);
        let (px, py) = ctx.suggested_padding(true);
        let mut row = w::row([])
            .spacing(5)
            .align_y(Alignment::Center)
            .push(symbol(f.map_or("few-clouds", |f| &f.icon), size));
        if ctx.is_horizontal() {
            if let Some(s) = city {
                if self.config.show_name {
                    row = row.push(ctx.text(s.city.name.clone()))
                }
                row = row.push(ctx.text(f.map_or_else(|| "—".into(), |f| format!("{}°", f.temp))));
                if self.failed.is_some() {
                    row = row.push(ctx.text("!"))
                }
            } else {
                row = row.push(ctx.text("天气"))
            }
        }
        let popup = self.popup;
        let open_manager = self.manager_open || (city.is_none() && self.host_manager());
        let btn =
            button::custom(w::layer_container(row).center_y(Length::Fixed((size + 2 * py) as f32)))
                .padding([0, px])
                .class(cosmic::theme::Button::AppletIcon)
                .on_press_with_rectangle(move |offset, bounds| {
                    if open_manager {
                        return Msg::Manage(true);
                    }
                    if let Some(id) = popup {
                        return Msg::Surface(destroy_popup(id));
                    }
                    Msg::Surface(app_popup::<App>(
                        |_| Default::default(),
                        move |app| {
                            let id = Id::unique();
                            app.popup = Some(id);
                            let mut settings = app.core.applet.get_popup_settings(
                                app.core.main_window_id().unwrap(),
                                id,
                                None,
                                None,
                                None,
                            );
                            settings.positioner.anchor_rect = Rectangle {
                                x: (bounds.x - offset.x) as i32,
                                y: (bounds.y - offset.y) as i32,
                                width: bounds.width as i32,
                                height: bounds.height as i32,
                            };
                            settings
                        },
                        Some(Box::new(|app| {
                            Element::from(popup::container(&app.core.applet, app.content()))
                                .map(cosmic::Action::App)
                        })),
                    ))
                });
        ctx.autosize_window(btn).into()
    }
    fn view_window(&self, _: Id) -> Element<'_, Msg> {
        self.content()
    }
    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        (!self.standalone).then(cosmic::applet::style)
    }
}
fn symbol(name: &str, size: u16) -> w::Icon {
    icon::from_name(format!("weather-{name}-symbolic"))
        .size(size)
        .into()
}
fn main() -> cosmic::iced::Result {
    if std::env::args().nth(1).as_deref() == Some("--cities") {
        let settings = cosmic::app::Settings::default()
            .size(cosmic::iced::Size::new(392., 518.))
            .size_limits(cosmic::iced::Limits::NONE.min_width(380.).min_height(255.));
        return cosmic::app::run::<App>(settings, true);
    }
    cosmic::applet::run::<App>(false)
}

impl App {
    fn host_manager(&self) -> bool {
        !self.standalone
            && self.inline != Some(true)
            && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
    }
    fn content(&self) -> Element<'_, Msg> {
        let mut body = w::column([]).spacing(14).padding(16).width(360);
        if self.write_error {
            body = body.push(text("无法保存，请检查 cities.json 文件。").size(13))
        }
        if self.manage || self.active().is_none() {
            let mut header = w::row([])
                .align_y(Alignment::Center)
                .push(text::title3("管理城市"))
                .push(w::space::horizontal());
            if self.active().is_some() {
                header = header.push(
                    button::text(if self.standalone {
                        "完成"
                    } else {
                        "返回天气"
                    })
                    .on_press(Msg::Manage(false)),
                )
            }
            body = body.push(header).push(
                w::row([])
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(
                        w::text_input("", &self.query)
                            .on_input(Msg::Input)
                            .on_submit(|_| Msg::Search),
                    )
                    .push(
                        button::suggested(if self.searching {
                            "搜索中"
                        } else {
                            "搜索"
                        })
                        .on_press(Msg::Search),
                    ),
            );
            if self.query.is_empty() && self.search_note.is_empty() {
                body = body.push(text::caption("输入城市名或拼音"));
            }
            if !self.search_note.is_empty() {
                body = body.push(text(&self.search_note).size(13))
            }
            if !self.results.is_empty() {
                let mut results = w::column([]).spacing(4);
                for city in &self.results {
                    results = results.push(
                        button::custom(
                            text::body(format!("{}  ·  {}", city.name, city.area))
                                .width(Length::Fill),
                        )
                        .padding([8, 12])
                        .class(cosmic::theme::Button::Standard)
                        .width(Length::Fill)
                        .on_press(Msg::Select(city.clone())),
                    );
                }
                body = body
                    .push(text::caption("选择搜索结果以添加"))
                    .push(self.scroll.list(1, results, 150));
            }
            if self.active().is_some() {
                body = body
                    .push(w::divider::horizontal::light())
                    .push(text::caption("已收藏 · 点击城市切换"));
                let mut saved = w::column([]).spacing(4);
                for (i, s) in self.config.cities.iter().enumerate() {
                    let label = format!(
                        "{}{}  {}",
                        if i == 0 { "✓ " } else { "" },
                        s.city.name,
                        s.city.area
                    );
                    saved = saved.push(
                        w::row([])
                            .width(Length::Fill)
                            .spacing(4)
                            .align_y(Alignment::Center)
                            .push(
                                button::custom(text::body(label).width(Length::Fill))
                                    .padding([8, 12])
                                    .class(cosmic::theme::Button::Text)
                                    .width(Length::Fill)
                                    .on_press(Msg::Select(s.city.clone())),
                            )
                            .push(
                                button::icon(icon::from_name("edit-delete-symbolic"))
                                    .tooltip("移除城市")
                                    .on_press(Msg::Remove(i)),
                            ),
                    );
                }
                body = body.push(self.scroll.list(
                    2,
                    saved,
                    (self.config.cities.len().min(4) * 44) as f32,
                ));
            } else {
                body = body.push(text("搜索并选择一个城市，天气将显示在顶栏。"))
            }
            body = body
                .push(
                    w::toggler(self.config.show_name)
                        .width(Length::Fill)
                        .spacing(12)
                        .label("顶栏显示城市名".to_string())
                        .on_toggle(Msg::Name),
                )
                .push(text::caption("城市搜索由 Open-Meteo / GeoNames 提供"));
        } else if let Some(s) = self.active() {
            body = body.push(
                w::row([])
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(text::title3(&s.city.name).width(Length::Fill))
                    .push(button::text("切换城市").on_press(Msg::Manage(true)))
                    .push(
                        button::icon(icon::from_name("view-refresh-symbolic"))
                            .tooltip("刷新")
                            .on_press(Msg::Refresh),
                    ),
            );
            if self.busy {
                body = body.push(text::caption("正在更新天气…"))
            }
            if let Some(e) = &self.failed {
                body = body.push(text(format!("{e}，请稍后刷新。")).size(13))
            }
            if let Some(f) = &s.weather {
                body = body
                    .push(
                        w::row([])
                            .spacing(12)
                            .align_y(Alignment::Center)
                            .push(symbol(&f.icon, 48))
                            .push(text(format!("{}°", f.temp)).size(44))
                            .push(text::title3(&f.desc)),
                    )
                    .push(text(&f.metrics).size(14));
                if !f.hours.is_empty() {
                    let mut hours = w::row([]).spacing(4);
                    for h in &f.hours {
                        hours = hours.push(
                            w::column([])
                                .spacing(5)
                                .width(Length::Fill)
                                .align_x(Alignment::Center)
                                .push(text::caption(&h.time))
                                .push(symbol(&h.icon, 24))
                                .push(text(format!("{}°", h.temp))),
                        );
                    }
                    body = body.push(w::divider::horizontal::light()).push(hours);
                }
                if !f.days.is_empty() {
                    body = body.push(w::divider::horizontal::light());
                    for d in &f.days {
                        body = body.push(
                            w::row([])
                                .spacing(12)
                                .align_y(Alignment::Center)
                                .push(text(&d.date).width(60))
                                .push(symbol(&d.icon, 20))
                                .push(text(&d.desc).width(Length::Fill))
                                .push(
                                    w::row([])
                                        .spacing(4)
                                        .push(
                                            text(format!("{}°", d.low))
                                                .width(38)
                                                .align_x(Alignment::End),
                                        )
                                        .push(text("/"))
                                        .push(
                                            text(format!("{}°", d.high))
                                                .width(38)
                                                .align_x(Alignment::End),
                                        ),
                                ),
                        );
                    }
                }
                body = body.push(text::caption(city_date(
                    &s.city.zone,
                    jiff::Timestamp::now(),
                )));
            }
        }
        body.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_city_midnight_follows_dst() {
        let before = "2026-03-08T05:00:00Z".parse::<jiff::Timestamp>().unwrap();
        assert_eq!(
            next_day("America/New_York", before),
            Some(before.as_second() + 23 * 3600)
        );
    }
    #[test]
    fn date_follows_city_midnight_and_weekday() {
        let midnight = "2026-12-31T16:00:00Z".parse().unwrap();
        assert_eq!(city_date("Asia/Shanghai", midnight), "1月1日 星期五");
        assert_eq!(city_date("America/New_York", midnight), "12月31日 星期四");
        let summer = "2026-07-05T04:30:00Z".parse().unwrap();
        assert_eq!(city_date("America/New_York", summer), "7月5日 星期日");
    }

    fn city(name: &str) -> City {
        City {
            name: name.into(),
            area: "中国".into(),
            province: name.into(),
            country: "CN".into(),
            lat: 30.,
            lon: 120.,
            zone: "Asia/Shanghai".into(),
        }
    }

    #[test]
    fn switching_deduplicates_and_survives_restart() {
        let mut settings = Config::default();
        settings.select(city("北京"));
        settings.select(city("上海"));
        settings.select(city("北京"));
        let saved = serde_json::to_vec(&settings).unwrap();
        let restored: Config = serde_json::from_slice(&saved).unwrap();
        assert_eq!(restored.cities.len(), 2);
        assert_eq!(restored.cities[0].city.name, "北京");
        assert_eq!(restored.cities[1].city.name, "上海");
    }

    #[test]
    fn stale_and_failed_responses_preserve_the_last_reading() {
        use cosmic::Application;
        let mut app = App {
            core: Core::default(),
            popup: None,
            scroll: Default::default(),
            config: Config::default(),
            manage: false,
            standalone: false,
            manager_open: false,
            inline: None,
            query: String::new(),
            results: vec![],
            searching: false,
            search_id: 0,
            search_note: String::new(),
            request_id: 3,
            busy: true,
            retry_at: 0,
            failed: None,
            write_error: false,
            invalid: true,
        };
        app.config.select(city("北京"));
        let mut f = Forecast {
            temp: 8,
            desc: "晴".into(),
            icon: "clear".into(),
            metrics: String::new(),
            stamp: String::new(),
            source: "UApi".into(),
            fetched: now(),
            hours: vec![],
            days: vec![],
        };
        app.config.cities[0].weather = Some(f.clone());
        f.temp = 33;
        let _ = app.update(Msg::Weather(2, Ok(f)));
        assert!(app.busy);
        let _ = app.update(Msg::Weather(3, Err("offline".into())));
        assert_eq!(app.active().unwrap().weather.as_ref().unwrap().temp, 8);
        assert!(app.failed.is_some());
        assert!(app.due().unwrap() > now() + 895);
        assert!(!app.busy);
    }
}
