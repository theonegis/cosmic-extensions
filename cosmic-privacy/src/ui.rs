use crate::{
    model::*,
    permissions::{self, Grant},
};
use cosmic::{
    Element,
    app::{Core, Task},
    iced::{Alignment, Length, Rectangle, Subscription, window::Id},
    surface::action::{app_popup, destroy_popup},
    widget::{self as w, button, icon, text},
};
use std::{
    collections::{BTreeSet, HashMap},
    os::unix::net::UnixDatagram,
    time::Duration,
};
mod resolver {
    mod cosmic {
        pub mod desktop {
            pub use freedesktop_desktop_entry as fde;
        }
    }
    include!("../../cosmic-icon-fix/resolver.rs");
}

#[path = "../../cosmic-shell-kit/src/popup.rs"]
mod popup;

#[derive(Clone, Debug)]
pub enum Msg {
    Scroll(popup::Event),
    Close(Id),
    Surface(cosmic::surface::Action),
    Refresh,
    Page(u8),
    Stop(Item),
    Clear,
    Ask(Grant, &'static str),
    Confirm,
    Cancel,
    Done(Result<(), String>),
    Grants(Result<Vec<Grant>, String>),
}
pub struct App {
    core: Core,
    popup: Option<Id>,
    scroll: popup::Scroll,
    window: bool,
    page: u8,
    snapshot: Snapshot,
    icons: HashMap<String, resolver::DesktopInfo>,
    grants: Vec<Grant>,
    confirm: Option<(Grant, &'static str)>,
    note: String,
}

fn symbol(kind: Kind, size: u16) -> w::Icon {
    let name = match kind {
        Kind::Mic => "microphone-sensitivity-high-symbolic",
        Kind::Camera => "camera-web-symbolic",
        Kind::Screen => "video-display-symbolic",
        Kind::Shot => "screenshot-symbolic",
        Kind::Control => "input-mouse-symbolic",
        Kind::Audio => "audio-speakers-symbolic",
    };
    // Panel clients can start with Cosmic as their private fallback theme.
    let outline = freedesktop_icons::lookup(name)
        .with_theme("Colloid-Tabler")
        .with_size(size)
        .force_svg()
        .with_cache()
        .find()
        .filter(|path| path.iter().any(|part| part == "Colloid-Tabler"));
    match outline {
        Some(path) => icon::icon(icon::from_path(path).symbolic(true)).size(size),
        None => icon::from_name(name).size(size).icon(),
    }
}
fn age(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} 秒")
    } else if seconds < 3600 {
        format!("{} 分钟", seconds / 60)
    } else {
        format!("{} 小时 {} 分钟", seconds / 3600, seconds / 60 % 60)
    }
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = bool;
    type Message = Msg;
    const APP_ID: &'static str = "io.github.theonegis.CosmicPrivacy";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(core: Core, window: bool) -> (Self, Task<Msg>) {
        let mut app = Self {
            core,
            popup: None,
            scroll: Default::default(),
            window,
            page: 0,
            snapshot: Snapshot::default(),
            icons: HashMap::new(),
            grants: vec![],
            confirm: None,
            note: String::new(),
        };
        app.refresh();
        if window {
            app.core.set_header_title("隐私活动".into());
        }
        (app, Task::none())
    }
    fn subscription(&self) -> Subscription<Msg> {
        // File replacement gives us immediate updates, including short captures.
        // Only views that display a duration need a ticking clock.
        let changes = Subscription::run(|| {
            cosmic::iced::stream::channel(
                4,
                |mut sender: cosmic::iced::futures::channel::mpsc::Sender<Msg>| async move {
                    use cosmic::iced::futures::{SinkExt, StreamExt};
                    use inotify::{Inotify, WatchMask};
                    loop {
                        if let Ok(w) = Inotify::init()
                            && w.watches()
                                .add(runtime(), WatchMask::MOVED_TO | WatchMask::DELETE_SELF)
                                .is_ok()
                            && let Ok(mut stream) = w.into_event_stream([0u8; 4096])
                        {
                            if sender.send(Msg::Refresh).await.is_err() {
                                return;
                            }
                            while let Some(Ok(event)) = stream.next().await {
                                if event.name.is_none() {
                                    break;
                                }
                                if event.name.as_deref() == Some("status.json".as_ref())
                                    && sender.send(Msg::Refresh).await.is_err()
                                {
                                    return;
                                }
                            }
                        }
                        if sender.send(Msg::Refresh).await.is_err() {
                            return;
                        }
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    }
                },
            )
        });
        if self.popup.is_some() || self.window {
            Subscription::batch([
                changes,
                cosmic::iced::time::every(Duration::from_secs(1)).map(|_| Msg::Refresh),
            ])
        } else {
            changes
        }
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
                    self.page = 0;
                    self.confirm = None;
                    self.note.clear();
                }
            }
            Msg::Refresh => self.refresh(),
            Msg::Page(page) => {
                self.confirm = None;
                self.page = page;
                self.note.clear();
                if page == 2 {
                    return cosmic::task::future(async {
                        cosmic::Action::App(Msg::Grants(permissions::list()))
                    });
                }
            }
            Msg::Stop(item) => {
                return cosmic::task::future(async move {
                    cosmic::Action::App(Msg::Done(crate::media::stop(&item)))
                });
            }
            Msg::Clear => {
                if let Ok(socket) = UnixDatagram::unbound() {
                    let _ = socket.send_to(b"clear", runtime().join("events"));
                }
            }
            Msg::Ask(grant, choice) => self.confirm = Some((grant, choice)),
            Msg::Cancel => self.confirm = None,
            Msg::Confirm => {
                if let Some((grant, choice)) = self.confirm.take() {
                    return cosmic::task::future(async move {
                        cosmic::Action::App(Msg::Grants(
                            grant.change(choice).and_then(|_| permissions::list()),
                        ))
                    });
                }
            }
            Msg::Done(r) => {
                self.note = r
                    .err()
                    .unwrap_or_else(|| "已请求停止，应用可能重新发起采集".into())
            }
            Msg::Grants(r) => match r {
                Ok(v) => self.grants = v,
                Err(e) => self.note = e,
            },
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        if self.window {
            return self.content();
        }
        let ctx = &self.core.applet;
        let (size, _) = ctx.suggested_size(true);
        let (px, py) = ctx.suggested_padding(true);
        if self.snapshot.active.is_empty() && self.popup.is_none() {
            return ctx
                .autosize_window(w::Space::new().width(1).height(1))
                .into();
        }
        let mut row = w::row([]).spacing(5).align_y(Alignment::Center);
        for kind in self
            .snapshot
            .active
            .iter()
            .map(|i| i.kind)
            .collect::<BTreeSet<_>>()
        {
            row = row.push(symbol(kind, size));
        }
        if self.snapshot.active.is_empty() {
            row = row.push(icon::from_name("security-high-symbolic").size(size).icon())
        }
        let popup = self.popup;
        let btn =
            button::custom(w::layer_container(row).center_y(Length::Fixed((size + 2 * py) as f32)))
                .padding([0, px])
                .class(cosmic::theme::Button::AppletIcon)
                .on_press_with_rectangle(move |offset, bounds| {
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
        if self.window {
            None
        } else {
            Some(cosmic::applet::style())
        }
    }
}
impl App {
    fn refresh(&mut self) {
        let s = Snapshot::read().unwrap_or_else(|_| Snapshot {
            unavailable: vec!["监测服务".into()],
            ..Default::default()
        });
        if s == self.snapshot {
            return;
        }
        let ids = s
            .active
            .iter()
            .chain(s.recent.iter().map(|(i, _)| i))
            .map(|i| i.app.clone())
            .filter(|n| !self.icons.contains_key(n))
            .collect::<std::collections::HashSet<_>>();
        if !ids.is_empty() {
            self.icons
                .extend(resolver::lookup(ids, &cosmic::icon_theme::default()));
        }
        self.snapshot = s;
    }
    fn item(&self, item: &Item, ended: Option<u64>) -> Element<'_, Msg> {
        let mut row = w::row([])
            .width(Length::Fill)
            .spacing(12)
            .align_y(Alignment::Center);
        let info = self.icons.get(&item.app);
        let icon = info
            .and_then(|i| i.icon.as_ref())
            .filter(|path| {
                !matches!(
                    path.file_stem().and_then(|s| s.to_str()),
                    Some("application-default" | "application-x-executable")
                )
            })
            .map(|p| icon::icon(icon::from_path(p.clone())).size(30))
            .unwrap_or_else(|| symbol(item.kind, 28));
        let name = info
            .map(|i| i.name.clone())
            .unwrap_or_else(|| item.app.clone());
        let time = age(now().saturating_sub(ended.unwrap_or(item.since)));
        let stamp = if ended.is_some() || matches!(item.kind, Kind::Shot) {
            format!("{time}前")
        } else {
            time
        };
        let mut labels = w::column([])
            .spacing(3)
            .width(Length::Fill)
            .push(text::body(name))
            .push(text::caption(format!("{}  ·  {}", item.via, stamp)));
        if item.pid > 0 {
            labels = labels.push(text::caption(format!("PID {}", item.pid)))
        }
        row = row.push(icon).push(labels);
        if ended.is_none() && item.stream.is_some() {
            row = row.push(button::standard("停止").on_press(Msg::Stop(item.clone())))
        }
        row.into()
    }
    fn content(&self) -> Element<'_, Msg> {
        let mut outer = w::column([]).spacing(14).padding(16).width(if self.window {
            Length::Fill
        } else {
            Length::Fixed(398.)
        });
        let mut top = w::row([])
            .width(Length::Fill)
            .spacing(8)
            .align_y(Alignment::Center);
        for (n, title) in ["当前活动", "最近使用", "权限管理"].into_iter().enumerate() {
            let class = if self.page == n as u8 {
                cosmic::theme::Button::Suggested
            } else {
                cosmic::theme::Button::Standard
            };
            let tab = button::custom(
                text::body(title)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .class(class)
            .padding([8, 4])
            .width(Length::FillPortion(1));
            top = top.push(tab.on_press(Msg::Page(n as u8)));
        }
        outer = outer.push(top);
        let mut rows = w::column([]).spacing(12).width(Length::Fill);
        match self.page {
            0 => {
                if self.snapshot.active.is_empty() {
                    rows = rows.push(text::body("当前未检测到敏感活动"))
                }
                for kind in self
                    .snapshot
                    .active
                    .iter()
                    .map(|i| i.kind)
                    .collect::<BTreeSet<_>>()
                {
                    rows = rows.push(
                        w::row([])
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .push(symbol(kind, 19))
                            .push(text::heading(kind.title())),
                    );
                    for item in self.snapshot.active.iter().filter(|i| i.kind == kind) {
                        rows = rows.push(self.item(item, None))
                    }
                    rows = rows.push(w::divider::horizontal::light());
                }
                for failed in &self.snapshot.unavailable {
                    rows = rows.push(text::caption(format!("{failed} 监测暂不可用")))
                }
                rows = rows.push(text::caption(
                    "非 PipeWire 采集请在对应应用中停止。浏览器活动通常只能识别到浏览器。",
                ));
            }
            1 => {
                rows = rows.push(text::caption(
                    "仅保留最近 20 条已结束的活动，退出会话后清除。",
                ));
                if self.snapshot.recent.is_empty() {
                    rows = rows.push(text::body("暂无记录"))
                } else {
                    rows = rows.push(button::text("清除记录").on_press(Msg::Clear))
                }
                for (i, end) in &self.snapshot.recent {
                    rows = rows
                        .push(
                            w::row([])
                                .spacing(8)
                                .push(symbol(i.kind, 18))
                                .push(text::heading(i.kind.title())),
                        )
                        .push(self.item(i, Some(*end)));
                }
            }
            _ => {
                rows=rows.push(text::caption("只管理 Portal 已保存的应用授权。重置后由系统决定是否再次询问。直接访问设备的应用不受此设置限制。"));
                if let Some((g, choice)) = &self.confirm {
                    let action = match *choice {
                        "yes" => "允许",
                        "no" => "禁止",
                        _ => "重置",
                    };
                    rows = rows
                        .push(text::body(format!(
                            "确认{action} {} 的{}权限？",
                            g.id,
                            resource(g)
                        )))
                        .push(
                            w::row([])
                                .spacing(8)
                                .push(w::space::horizontal())
                                .push(button::standard("取消").on_press(Msg::Cancel))
                                .push(button::suggested("确认").on_press(Msg::Confirm)),
                        );
                } else {
                    if self.grants.is_empty() {
                        rows = rows.push(text::body("暂无可管理的授权记录"))
                    }
                    for g in &self.grants {
                        let state = match g.decision.as_str() {
                            "yes" => "允许",
                            "no" => "禁止",
                            _ => "询问",
                        };
                        rows = rows
                            .push(
                                w::column([])
                                    .spacing(3)
                                    .push(text::body(g.id.clone()))
                                    .push(text::caption(format!("{} · {state}", resource(g)))),
                            )
                            .push(
                                w::row([])
                                    .spacing(8)
                                    .push(w::space::horizontal())
                                    .push(
                                        button::standard("允许")
                                            .on_press(Msg::Ask(g.clone(), "yes")),
                                    )
                                    .push(
                                        button::standard("禁止")
                                            .on_press(Msg::Ask(g.clone(), "no")),
                                    )
                                    .push(
                                        button::text("重置").on_press(Msg::Ask(g.clone(), "reset")),
                                    ),
                            );
                    }
                }
            }
        }
        if !self.note.is_empty() {
            outer = outer.push(text::caption(&self.note))
        }
        outer
            .push(w::container(self.scroll.list(0, rows, Length::Shrink)).max_height(400))
            .into()
    }
}
fn resource(g: &Grant) -> &'static str {
    match g.resource.as_str() {
        "camera" => "摄像头",
        "microphone" => "麦克风",
        _ => "截图",
    }
}
