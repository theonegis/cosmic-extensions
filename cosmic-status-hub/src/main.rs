// SPDX-License-Identifier: GPL-3.0-only
mod bus;
mod model;
const COLUMNS: usize = 5;
use bus::{Action, Command, Entry};
use cosmic::{
    Element,
    app::{Core, Task},
    iced::{self, Alignment, Length, Subscription, mouse::ScrollDelta, window::Id},
    surface::action::{app_popup, destroy_popup},
    widget::{self as w, button, icon, text},
};
use iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use model::*;
#[path = "../../cosmic-shell-kit/src/popup.rs"]
mod popup;

#[derive(Debug, Clone)]
enum Msg {
    Scroll(popup::Event),
    Layout(String, i32, Vec<Entry>),
    MenuChanged(String),
    Items(Vec<Item>),
    Ready(tokio::sync::mpsc::Sender<Command>),
    Offline,
    Failed(String),
    Surface(cosmic::surface::Action),
    Close(Id),
    Open(Page),
    Back,
    Manage,
    Act(String, Action),
    Edit(Key, Change),
    Hover(String, bool),
    LeaveList,
}
#[derive(Debug, Clone, Default)]
enum Page {
    #[default]
    Tray,
    Manage,
    Menu(String, Vec<i32>),
}
#[derive(Default)]
struct App {
    core: Core,
    popup: Option<Id>,
    scroll: popup::Scroll,
    items: Vec<Item>,
    hovered: Option<String>,
    settings: Settings,
    page: Page,
    menu: Option<Vec<Entry>>,
    error: String,
    channel: Option<tokio::sync::mpsc::Sender<Command>>,
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Message = Msg;
    type Flags = ();
    const APP_ID: &'static str = "local.cosmic.StatusHub";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(core: Core, _: ()) -> (Self, Task<Msg>) {
        (
            Self {
                core,
                settings: Settings::load(),
                ..Default::default()
            },
            Task::none(),
        )
    }
    fn subscription(&self) -> Subscription<Msg> {
        let tray = Subscription::run(bus::watch);
        if self.hovered.is_none() {
            return tray;
        }
        Subscription::batch([
            tray,
            iced::event::listen_with(|event, _, _| {
                matches!(event, iced::Event::Mouse(iced::mouse::Event::CursorLeft))
                    .then_some(Msg::LeaveList)
            }),
        ])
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
                    self.hovered = None;
                    self.page = Page::Tray;
                    self.menu = None;
                    self.error.clear()
                }
            }
            Msg::Ready(sender) => {
                self.channel = Some(sender);
                self.error.clear()
            }
            Msg::Offline => {
                self.channel = None;
                self.items.clear();
                self.page = Page::Tray;
                self.error = "正在重新连接托盘服务…".into()
            }
            Msg::Items(mut items) => {
                self.settings.sort(&mut items);
                self.items = items;
                if let Page::Menu(a, _) = &self.page
                    && self.item(a).is_none()
                {
                    self.page = Page::Tray
                }
            }
            Msg::Failed(a) => {
                if matches!(&self.page,Page::Menu(addr,_) if *addr==a) {
                    self.error = "应用没有响应，请稍后重试".into();
                    self.menu = Some(vec![])
                }
            }
            Msg::LeaveList => self.hovered = None,
            Msg::Hover(address, inside) => {
                if inside {
                    self.hovered = Some(address);
                } else if self.hovered.as_ref() == Some(&address) {
                    self.hovered = None;
                }
            }
            Msg::Edit(key, change) => {
                let mut next = self.settings.clone();
                next.adjust(&key, change, &self.items);
                match next.save() {
                    Ok(()) => {
                        self.settings = next;
                        self.settings.sort(&mut self.items);
                        self.error.clear()
                    }
                    Err(e) => self.error = format!("无法保存设置 · {e}"),
                }
            }
            Msg::Layout(addr, parent, rows) => {
                if matches!(&self.page,Page::Menu(a,path) if a==&addr && path.last()==Some(&parent))
                {
                    self.menu = Some(rows);
                    self.error.clear()
                }
            }
            Msg::MenuChanged(a) => {
                if let Page::Menu(addr, path) = &self.page
                    && *addr == a
                {
                    self.send(&a, Action::Menu(*path.last().unwrap(), false))
                }
            }
            Msg::Act(a, action) => {
                self.send(&a, action.clone());
                if matches!(action, Action::Click(_) | Action::Primary | Action::Middle)
                    && let Some(id) = self.popup
                {
                    return self.update(Msg::Surface(destroy_popup(id)));
                }
            }
            Msg::Manage => return self.update(Msg::Open(Page::Manage)),
            Msg::Back => {
                if let Page::Menu(a, path) = &mut self.page
                    && path.len() > 1
                {
                    path.pop();
                    let next = Page::Menu(a.clone(), path.clone());
                    return self.update(Msg::Open(next));
                }
                return self.update(Msg::Open(Page::Tray));
            }
            Msg::Open(page) => {
                self.hovered = None;
                if matches!(page, Page::Tray)
                    && matches!(self.page, Page::Tray)
                    && let Some(id) = self.popup
                {
                    return self.update(Msg::Surface(destroy_popup(id)));
                }
                self.error.clear();
                self.menu = None;
                if let Page::Menu(a, path) = &page {
                    if !self.item(a).is_some_and(|i| i.menu.is_some()) {
                        return self.update(Msg::Act(a.clone(), Action::Menu(0, true)));
                    }
                    self.send(a, Action::Menu(*path.last().unwrap(), true))
                }
                self.page = page;
                if self.popup.is_none() {
                    return self.update(Msg::Surface(app_popup::<App>(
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
                            // Size the actual blur surface, not just its centered content.
                            let width = if matches!(app.page, Page::Tray) {
                                300.
                            } else {
                                360.
                            };
                            let limits = iced::Limits::NONE
                                .min_width(width)
                                .max_width(width)
                                .min_height(1.)
                                .max_height(1000.);
                            Element::from(
                                app.core
                                    .applet
                                    .popup_container(app.content())
                                    .limits(limits),
                            )
                            .map(cosmic::Action::App)
                        })),
                    )));
                }
            }
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        let ctx = &self.core.applet;
        let (size, _) = ctx.suggested_size(true);
        let (px, py) = ctx.suggested_padding(true);
        let mark = || {
            icon::icon(
                icon::from_svg_bytes(
                    include_bytes!("../../cosmic-tabler-icons/assets/activity.svg").as_slice(),
                )
                .symbolic(true),
            )
            .size(size)
        };
        let make_toggle = || {
            w::mouse_area(
                button::custom(mark())
                    .class(cosmic::theme::Button::AppletIcon)
                    .padding([py, px])
                    .on_press(Msg::Open(Page::Tray)),
            )
            .on_right_press(Msg::Manage)
        };
        let mut row = w::row([]).align_y(Alignment::Center);
        if self.settings.left {
            row = row.push(make_toggle())
        }
        for item in self
            .items
            .iter()
            .filter(|i| self.settings.pinned.contains(&i.key) && self.settings.visible(i))
        {
            row = row.push(self.interactive(item, size, [py, px], true));
        }
        if !self.settings.left {
            row = row.push(make_toggle())
        }
        ctx.autosize_window(row).into()
    }
    fn view_window(&self, _: Id) -> Element<'_, Msg> {
        self.content()
    }
    fn style(&self) -> Option<iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
impl App {
    fn item(&self, a: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.address == a)
    }
    fn send(&self, a: &str, cmd: Action) {
        if let (Some(tx), Some(i)) = (&self.channel, self.item(a)) {
            let _ = tx.try_send((a.into(), i.menu.clone(), cmd));
        }
    }
    fn interactive(
        &self,
        i: &Item,
        size: u16,
        pad: [u16; 2],
        panel: bool,
    ) -> Element<'static, Msg> {
        let addr = i.address.clone();
        let menu = Msg::Open(Page::Menu(addr.clone(), vec![0]));
        let press = if i.menu_only {
            menu.clone()
        } else {
            Msg::Act(addr.clone(), Action::Primary)
        };
        let mut b = button::custom(icon::icon(i.image.clone()).size(size))
            .class(cosmic::theme::Button::Icon)
            .padding(pad)
            .on_press(press);
        if panel {
            b = b.class(cosmic::theme::Button::AppletIcon)
        }
        w::mouse_area(b)
            .on_right_press(menu)
            .on_middle_press(Msg::Act(addr.clone(), Action::Middle))
            .on_scroll(move |delta| {
                let (x, y) = match delta {
                    ScrollDelta::Lines { x, y } => (x * 120., y * 120.),
                    ScrollDelta::Pixels { x, y } => (x, y),
                };
                let (v, axis) = if x.abs() > y.abs() {
                    (x, "horizontal")
                } else {
                    (y, "vertical")
                };
                Msg::Act(addr.clone(), Action::Scroll(v.round() as i32, axis))
            })
            .into()
    }
    fn content(&self) -> Element<'_, Msg> {
        let mut body = w::column([]).spacing(14).padding(16).width(Length::Fill);
        let mut list = w::column([]).spacing(4).width(Length::Fill);
        let title = match &self.page {
            Page::Tray => "状态中心",
            Page::Manage => "管理托盘",
            Page::Menu(a, _) => self.item(a).map_or("应用菜单", |i| i.title.as_str()),
        };
        let mut header = w::row([]).align_y(Alignment::Center).spacing(8);
        if !matches!(self.page, Page::Tray) {
            header = header
                .push(button::icon(icon::from_name("go-previous-symbolic")).on_press(Msg::Back))
        }
        header = header
            .push(text::title3(title))
            .push(w::space::horizontal());
        if matches!(self.page, Page::Tray) {
            header = header.push(button::text("管理").on_press(Msg::Manage))
        }
        body = body.push(header).push(w::divider::horizontal::light());
        match &self.page {
            Page::Tray => {
                let mut row = w::row([]).spacing(6);
                let mut count = 0;
                for i in self
                    .items
                    .iter()
                    .filter(|i| self.settings.visible(i) && !self.settings.pinned.contains(&i.key))
                {
                    row = row.push(self.interactive(i, 32, [8, 8], false));
                    count += 1;
                    if count % COLUMNS == 0 {
                        list = list.push(row);
                        row = w::row([]).spacing(6)
                    }
                }
                if count % COLUMNS != 0 {
                    list = list.push(row)
                }
                if count == 0 {
                    list = list.push(text::body("暂无其他托盘应用"))
                }
            }
            Page::Manage => {
                for (n, i) in self.items.iter().enumerate() {
                    let edit = |change| Msg::Edit(i.key.clone(), change);
                    let pin = self.settings.pinned.contains(&i.key);
                    let hide = self.settings.hidden.contains(&i.key);
                    let name = text::body(i.title.as_str()).width(Length::Fill);
                    let name = if self.hovered.as_ref() == Some(&i.address) {
                        name.wrapping(Wrapping::WordOrGlyph)
                            .line_height(iced::Pixels(18.))
                    } else {
                        name.wrapping(Wrapping::None)
                            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                    };
                    let label = w::row([])
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .width(Length::Fill)
                        .push(w::container(icon::icon(i.image.clone()).size(24)).center_y(36))
                        .push(name);
                    // on_enter captures motion before the list can track its own boundary.
                    let label = if self.hovered.as_ref() == Some(&i.address) {
                        w::mouse_area(label).on_exit(Msg::Hover(i.address.clone(), false))
                    } else {
                        w::mouse_area(label).on_move(move |_| Msg::Hover(i.address.clone(), true))
                    };
                    let control = |svg: &'static [u8], hint: &'static str, change| {
                        button::icon(icon::from_svg_bytes(svg).symbolic(true))
                            .icon_size(18)
                            .padding(7)
                            .tooltip(hint)
                            .on_press(edit(change))
                    };
                    let line = w::row([])
                        .width(Length::Fill)
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .push(label)
                        .push(if pin {
                            control(
                                include_bytes!("../icons/pin-off.svg"),
                                "取消固定",
                                Change::Pin,
                            )
                            .selected(true)
                        } else {
                            control(
                                include_bytes!("../icons/pin.svg"),
                                "固定到顶栏",
                                Change::Pin,
                            )
                        })
                        .push(if hide {
                            control(include_bytes!("../icons/eye.svg"), "重新显示", Change::Hide)
                        } else {
                            control(include_bytes!("../icons/eye-off.svg"), "隐藏", Change::Hide)
                        })
                        .push(
                            button::icon(icon::from_name("go-up-symbolic"))
                                .icon_size(18)
                                .padding(7)
                                .on_press_maybe((n > 0).then(|| edit(Change::Swap(-1)))),
                        )
                        .push(
                            button::icon(icon::from_name("go-down-symbolic"))
                                .icon_size(18)
                                .padding(7)
                                .on_press_maybe(
                                    (n + 1 < self.items.len()).then(|| edit(Change::Swap(1))),
                                ),
                        );
                    list = list.push(line);
                }
                if self.items.is_empty() {
                    list = list.push(text::body("等待应用注册托盘…"))
                }
            }
            Page::Menu(a, path) => {
                if let Some(entries) = &self.menu {
                    if entries.is_empty() && self.error.is_empty() {
                        list = list.push(text::body("应用未提供菜单项"))
                    }
                    for e in entries {
                        if e.divider {
                            list = list.push(w::divider::horizontal::light());
                            continue;
                        }
                        let mut line = w::row([]).align_y(Alignment::Center).spacing(6);
                        line = line
                            .push(
                                text::body(if e.checked == Some(true) { "✓" } else { "" })
                                    .width(16),
                            )
                            .push(text::body(e.label.as_str()).width(Length::Fill));
                        let action = if e.sub {
                            line = line.push(
                                icon::icon(icon::from_name("go-next-symbolic").handle()).size(16),
                            );
                            let mut next = path.clone();
                            next.push(e.id);
                            Msg::Open(Page::Menu(a.clone(), next))
                        } else {
                            Msg::Act(a.clone(), Action::Click(e.id))
                        };
                        list = list.push(
                            button::custom(line)
                                .class(cosmic::theme::Button::ListItem([12.; 4]))
                                .padding([7, 6])
                                .width(Length::Fill)
                                .on_press_maybe(e.enabled.then_some(action)),
                        );
                    }
                } else {
                    list = list.push(text::body("正在读取菜单…"))
                }
            }
        }
        let list = w::container(self.scroll.list(0, list, Length::Shrink)).max_height(400);
        // The scrollable masks the cursor for its children outside its bounds.
        body = if matches!(self.page, Page::Manage) {
            body.push(w::mouse_area(list).on_exit(Msg::LeaveList))
        } else {
            body.push(list)
        };
        if !self.error.is_empty() {
            body = body.push(text::caption(&self.error))
        }
        body.into()
    }
}
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if std::env::args().nth(1).as_deref() == Some("--probe") {
        return bus::runtime().block_on(bus::probe());
    }
    cosmic::applet::run::<App>(())?;
    Ok(())
}
