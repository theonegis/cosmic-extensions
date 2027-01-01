// SPDX-License-Identifier: GPL-3.0-only
mod process;
mod windows;
use cosmic::{
    Element,
    app::{Core, Task},
    iced::{self, Alignment, Length, Rectangle, Subscription, window::Id},
    surface::action::{app_popup, destroy_popup},
    widget::{self as w, button, icon, text},
};
use process::{Row, Target};
use std::time::Duration;

#[path = "../../cosmic-shell-kit/src/popup.rs"]
mod popup;

#[derive(Debug, Clone)]
enum Msg {
    Scroll(popup::Event),
    Surface(cosmic::surface::Action),
    Close(Id),
    Windows(Result<Vec<String>, String>),
    Refresh,
    Scanned(u64, Vec<Row>),
    Select(String),
    Ask(bool),
    Cancel,
    Confirm,
    Finished(Result<(), String>),
}
#[derive(Default)]
struct App {
    core: Core,
    popup: Option<Id>,
    scroll: popup::Scroll,
    ids: Vec<String>,
    rows: Vec<Row>,
    selected: Option<String>,
    confirm: Option<(Target, bool)>,
    generation: u64,
    loading: bool,
    busy: bool,
    note: String,
    disconnected: bool,
}
fn watch() -> impl iced::futures::Stream<Item = Msg> {
    let (out, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        let notify = |ids| {
            let _ = out.unbounded_send(Msg::Windows(Ok(ids)));
        };
        if let Err(e) = windows::listen(Some(&notify)) {
            let _ = out.unbounded_send(Msg::Windows(Err(e.to_string())));
        }
    });
    rx
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Message = Msg;
    type Flags = ();
    const APP_ID: &'static str = "local.cosmic.AppControl";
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
                ..Default::default()
            },
            Task::none(),
        )
    }
    fn subscription(&self) -> Subscription<Msg> {
        let events = Subscription::run(watch);
        if self.popup.is_some() {
            Subscription::batch([
                Subscription::run(|| iced::futures::stream::once(async { Msg::Refresh })),
                events,
                iced::time::every(Duration::from_secs(4)).map(|_| Msg::Refresh),
            ])
        } else {
            events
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
                    self.selected = None;
                    self.confirm = None;
                    self.note.clear();
                    self.rows.clear();
                    self.generation += 1;
                    self.loading = false
                }
            }
            Msg::Windows(result) => {
                self.disconnected = result.is_err();
                self.ids = result.unwrap_or_default();
                self.generation += 1;
                self.loading = false;
                if self.selected.as_ref().is_some_and(|id| {
                    !self
                        .ids
                        .iter()
                        .any(|x| x.trim().trim_end_matches(".desktop") == id)
                }) {
                    self.selected = None;
                    self.confirm = None;
                }
                return self.refresh();
            }
            Msg::Refresh => return self.refresh(),
            Msg::Scanned(g, rows) => {
                if g == self.generation {
                    self.loading = false;
                    self.rows = rows;
                }
            }
            Msg::Select(id) => {
                if !self.busy {
                    self.selected = Some(id);
                    self.note.clear()
                }
            }
            Msg::Ask(restart) => {
                if !self.busy {
                    self.confirm = self
                        .chosen()
                        .and_then(|r| r.target.clone())
                        .map(|t| (t, restart));
                    self.note.clear();
                }
            }
            Msg::Cancel => {
                self.confirm = None;
                return self.refresh();
            }
            Msg::Confirm => {
                if let Some((t, restart)) = self.confirm.take() {
                    self.busy = true;
                    self.note = if restart {
                        "正在重启…"
                    } else {
                        "正在退出…"
                    }
                    .into();
                    let ids = self.ids.clone();
                    return cosmic::task::future(async move {
                        let result =
                            tokio::task::spawn_blocking(move || process::act(t, restart, ids))
                                .await
                                .unwrap_or_else(|_| Err("操作失败".into()));
                        cosmic::Action::App(Msg::Finished(result))
                    });
                }
            }
            Msg::Finished(result) => {
                self.busy = false;
                self.selected = None;
                self.note = result.err().unwrap_or_default();
                return self.refresh();
            }
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        let ctx = &self.core.applet;
        let (size, _) = ctx.suggested_size(true);
        let (px, py) = ctx.suggested_padding(true);
        let mark=icon::icon(icon::from_svg_bytes(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="3"/><path d="M5 12h3l2-4 3.5 8 2-4H19"/></g></svg>"#.as_slice()).symbolic(true)).size(size);
        let popup = self.popup;
        let btn = button::custom(
            w::layer_container(mark).center_y(Length::Fixed((size + 2 * py) as f32)),
        )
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
                    let mut s = app.core.applet.get_popup_settings(
                        app.core.main_window_id().unwrap(),
                        id,
                        None,
                        None,
                        None,
                    );
                    s.positioner.anchor_rect = Rectangle {
                        x: (bounds.x - offset.x) as i32,
                        y: (bounds.y - offset.y) as i32,
                        width: bounds.width as i32,
                        height: bounds.height as i32,
                    };
                    s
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
    fn style(&self) -> Option<iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
impl App {
    fn refresh(&mut self) -> Task<Msg> {
        if self.popup.is_none() || self.busy || self.loading || self.confirm.is_some() {
            return Task::none();
        }
        self.loading = true;
        let ids = self.ids.clone();
        let g = self.generation;
        cosmic::task::future(async move {
            let rows = tokio::task::spawn_blocking(move || process::scan(&ids))
                .await
                .unwrap_or_default();
            cosmic::Action::App(Msg::Scanned(g, rows))
        })
    }
    fn chosen(&self) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| Some(&r.id) == self.selected.as_ref())
    }
    fn content(&self) -> Element<'_, Msg> {
        let mut body = w::column([]).spacing(14).padding(16).width(408);
        if let Some((t, restart)) = &self.confirm {
            let action = if *restart {
                "强制退出并重启"
            } else {
                "强制退出"
            };
            let name = self.chosen().map(|r| r.name.as_str()).unwrap_or(&t.id);
            return body
                .push(text::title3(format!("{action} {name}？")))
                .push(text::body(format!(
                    "将立即终止 {} 个进程，未保存的内容会丢失。",
                    t.count()
                )))
                .push(text::caption(format!(
                    "{}\n主进程  {}",
                    t.binary(),
                    t.pids()
                )))
                .push(
                    w::row([])
                        .spacing(8)
                        .push(w::space::horizontal())
                        .push(button::standard("取消").on_press(Msg::Cancel))
                        .push(button::destructive(action).on_press(Msg::Confirm)),
                )
                .into();
        }
        body = body.push(
            w::row([])
                .align_y(Alignment::Center)
                .push(text::title3("运行中的应用"))
                .push(w::space::horizontal())
                .push(text::caption(format!("{} 个应用", self.rows.len()))),
        );
        if self.rows.is_empty() {
            body = body.push(text::body(if self.disconnected {
                "无法连接桌面窗口服务"
            } else if self.loading {
                "正在读取…"
            } else {
                "当前没有应用窗口"
            }))
        } else {
            let mut list = w::column([]).spacing(4).width(Length::Fill);
            for row in &self.rows {
                let selected = Some(&row.id) == self.selected.as_ref();
                let img = row
                    .icon
                    .clone()
                    .map(icon::from_path)
                    .unwrap_or_else(|| icon::from_name("application-x-executable").handle());
                let meta = if let Some(t) = &row.target {
                    format!(
                        "{} 个窗口  ·  PID {}  ·  {} 个进程",
                        row.windows,
                        t.pids(),
                        t.count()
                    )
                } else {
                    format!("{} 个窗口  ·  无法核实进程", row.windows)
                };
                let mut line = w::row([])
                    .width(Length::Fill)
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(icon::icon(img).size(32))
                    .push(
                        w::column([])
                            .spacing(3)
                            .width(Length::Fill)
                            .push(text::body(&row.name))
                            .push(text::caption(meta)),
                    );
                if selected {
                    line = line.push(icon::from_name("object-select-symbolic").size(18).icon())
                }
                list = list.push(
                    button::custom(line)
                        .width(Length::Fill)
                        .padding([9, 12])
                        .class(cosmic::theme::Button::ListItem([12.; 4]))
                        .selected(selected)
                        .on_press(Msg::Select(row.id.clone())),
                );
            }
            body =
                body.push(w::container(self.scroll.list(0, list, Length::Shrink)).max_height(360))
        }
        let ready = !self.busy && self.chosen().is_some_and(|r| r.target.is_some());
        if !self.note.is_empty() {
            body = body.push(text::caption(&self.note))
        } else if self.selected.is_some() && !ready {
            body = body.push(text::caption("无法唯一核实应用归属，已禁用操作。"))
        }
        body.push(w::divider::horizontal::light())
            .push(
                w::row([])
                    .spacing(8)
                    .push(w::space::horizontal())
                    .push(button::standard("重启").on_press_maybe(ready.then_some(Msg::Ask(true))))
                    .push(
                        button::destructive("退出")
                            .on_press_maybe(ready.then_some(Msg::Ask(false))),
                    ),
            )
            .into()
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--check") {
        for r in process::scan(&windows::listen(None)?) {
            println!(
                "{} {} {:?}",
                r.id,
                r.windows,
                r.target.map(|t| (t.pids(), t.count()))
            );
        }
        return Ok(());
    }
    cosmic::applet::run::<App>(())?;
    Ok(())
}
