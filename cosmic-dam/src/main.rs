// SPDX-License-Identifier: GPL-3.0-only
#[path = "../../cosmic-overlays/src/theme.rs"]
mod theme;

use gtk::{
    Orientation::{Horizontal, Vertical},
    gio, glib,
    prelude::*,
};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::Command,
    rc::Rc,
};

const PAGES: [(&str, &str, &str, &str); 7] = [
    (
        "tools",
        "按需工具",
        "preferences-system-symbolic",
        "手动执行一次，结果会在这里显示。",
    ),
    (
        "live",
        "常驻功能",
        "utilities-system-monitor-symbolic",
        "控制后台服务和登录启动，调整面板与搜索偏好。",
    ),
    (
        "auto",
        "自动维护",
        "view-refresh-symbolic",
        "由配置变化、系统更新或定时检查触发。暂停维护会保留现有设置。",
    ),
    (
        "desktop",
        "桌面组件",
        "video-display-symbolic",
        "添加或移除桌面卡片。右键卡片可调整尺寸，拖动可更改位置。",
    ),
    (
        "panel",
        "顶栏组件",
        "view-grid-symbolic",
        "按实际位置管理小程序。卸载只会移除顶栏入口，不会删除程序。",
    ),
    (
        "apps",
        "应用适配",
        "application-x-executable-symbolic",
        "按应用管理专项修复、启动后端与自动适配。手动修改的启动项会受到保护。",
    ),
    (
        "keys",
        "快捷键",
        "input-keyboard-symbolic",
        "设置跨屏移动、工作区和应用启动快捷键。Ctrl + Space 由输入法处理。",
    ),
];
type Args = Vec<String>;
fn bin() -> PathBuf {
    glib::home_dir().join(".local/bin")
}
fn run(args: Args) -> Result<String, String> {
    let p = Command::new(bin().join("dam"))
        .args(&args)
        .env("SYSTEMD_PAGER", "cat")
        .output()
        .map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&p.stdout).trim().to_owned();
    if p.status.success() {
        Ok(out)
    } else {
        let err = String::from_utf8_lossy(&p.stderr);
        Err(format!("{}\n{}", out, err.trim()).trim().to_owned())
    }
}
fn label(s: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(s)
        .xalign(0.)
        .wrap(!matches!(class, "logo" | "navname" | "title"))
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build();
    if !class.is_empty() {
        l.add_css_class(class);
    }
    l
}
fn glyph(name: &str, size: i32) -> gtk::Image {
    let icons = gtk::IconTheme::for_display(&gtk::gdk::Display::default().unwrap());
    let fallback = match name {
        "utilities-system-monitor-symbolic" => "media-playback-start-symbolic",
        "emblem-ok-symbolic" => "object-select-symbolic",
        "preferences-desktop-theme-symbolic" => "preferences-system-symbolic",
        _ => "application-x-executable-symbolic",
    };
    let img = gtk::Image::from_icon_name(if icons.has_icon(name) { name } else { fallback });
    img.set_pixel_size(size);
    img
}
fn show_text(win: &gtk::ApplicationWindow, title: &str, txt: &str) {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .left_margin(22)
        .right_margin(22)
        .top_margin(18)
        .bottom_margin(18)
        .pixels_below_lines(4)
        .build();
    view.buffer()
        .set_text(if txt.is_empty() { "暂无记录" } else { txt });
    let scroll = gtk::ScrolledWindow::builder().child(&view).build();
    gtk::Window::builder()
        .title(title)
        .transient_for(win)
        .destroy_with_parent(true)
        .default_width(680)
        .default_height(460)
        .child(&scroll)
        .build()
        .present();
}
struct Ui {
    win: gtk::ApplicationWindow,
    nav: gtk::ListBox,
    query: gtk::SearchEntry,
    refresh: gtk::Button,
    title: gtk::Label,
    sub: gtk::Label,
    scroll: gtk::ScrolledWindow,
    body: gtk::Box,
    note: gtk::Label,
    busy: gtk::Spinner,
    page: Cell<usize>,
    rows: RefCell<Vec<Value>>,
}
impl Ui {
    fn running(&self, yes: bool) {
        self.busy.set_spinning(yes);
        self.nav.set_sensitive(!yes);
        self.refresh.set_sensitive(!yes);
        self.body.set_sensitive(!yes);
    }
    fn fetch(self: &Rc<Self>, message: String, app: Option<String>) {
        let page = PAGES[self.page.get()].0;
        self.running(true);
        self.note.set_label("正在读取…");
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let query = app.clone();
            let result = gio::spawn_blocking(move || {
                let mut args = vec!["hub".into(), page.into()];
                args.extend(query);
                let body = run(args)?;
                serde_json::from_str::<Vec<Value>>(&body).map_err(|e| e.to_string())
            })
            .await
            .unwrap_or_else(|_| Err("读取失败".into()));
            ui.running(false);
            match result {
                Ok(data) => {
                    let count = data.len();
                    if let Some(id) = app {
                        let mut rows = ui.rows.borrow_mut();
                        if let Some(i) = rows.iter().position(|row| row["id"] == id) {
                            rows.splice(i..=i, data);
                        }
                    } else {
                        *ui.rows.borrow_mut() = data;
                    }
                    ui.render();
                    ui.note.set_label(
                        if message.is_empty() {
                            format!("{count} 项")
                        } else {
                            message
                        }
                        .as_str(),
                    );
                }
                Err(e) => {
                    if app.is_none() {
                        ui.rows.borrow_mut().clear();
                        ui.render();
                    }
                    ui.note.set_label("读取失败，请刷新");
                    show_text(&ui.win, "无法加载此页", &e);
                }
            }
        });
    }
    fn execute(self: &Rc<Self>, title: String, kind: String, args: Args, app: Option<String>) {
        if self.busy.is_spinning() {
            return;
        }
        if kind == "launch" {
            if !matches!(
                args.first().map(String::as_str),
                Some("cosmic-privacy" | "blur-app-shell")
            ) {
                return;
            }
            match Command::new(bin().join(&args[0])).args(&args[1..]).spawn() {
                Ok(mut child) => {
                    gio::spawn_blocking(move || child.wait());
                }
                Err(err) => show_text(&self.win, &title, &err.to_string()),
            }
            return;
        }
        self.running(true);
        self.note.set_label("正在执行…");
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || run(args))
                .await
                .unwrap_or_else(|_| Err("操作中断".into()));
            ui.running(false);
            match result {
                Ok(txt) if kind == "view" => {
                    ui.note.set_label("已完成");
                    show_text(&ui.win, &title, &txt);
                }
                Ok(txt) => {
                    let summary =
                        if txt.is_empty() || txt.lines().count() > 1 || txt.chars().count() > 45 {
                            if !txt.is_empty() {
                                show_text(&ui.win, &title, &txt);
                            }
                            "操作已完成".to_owned()
                        } else {
                            txt
                        };
                    ui.fetch(summary, app);
                }
                Err(e) => {
                    ui.note.set_label("操作未完成");
                    show_text(&ui.win, &title, &e);
                }
            }
        });
    }
    fn button(
        self: &Rc<Self>,
        item: &Value,
        action: &Value,
        parent: &gtk::Box,
        menu: Option<&gtk::Popover>,
    ) {
        let app = item["id"].as_str().map(str::to_owned);
        let name = action["label"].as_str().unwrap_or_default();
        let title = item["title"].as_str().unwrap_or_default();
        let title = if item["menu"].is_string() {
            format!("更改 {title}？")
        } else {
            format!("{title} · {name}")
        };
        let kind = action["kind"].as_str().unwrap_or_default().to_owned();
        let confirm = action["confirm"].as_str().unwrap_or_default().to_owned();
        let args: Args = action["args"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let button = gtk::Button::with_label(name);
        button.set_valign(gtk::Align::Center);
        let spin = action["number"].as_u64().map(|n| {
            let w = gtk::SpinButton::with_range(0., 50., 1.);
            w.set_valign(gtk::Align::Center);
            w.set_value(n as f64);
            parent.append(&w);
            w
        });
        if menu.is_some() {
            button.add_css_class("flat");
        } else {
            button.add_css_class("action");
        }
        let weak = Rc::downgrade(self);
        let pop = menu.map(|p| p.downgrade());
        button.connect_clicked(move |_| {
            if let Some(p) = pop.as_ref().and_then(|p| p.upgrade()) {
                p.popdown()
            }
            let Some(ui) = weak.upgrade() else { return };
            let mut args = args.clone();
            if let Some(w) = &spin {
                w.update();
                args.push(w.value_as_int().to_string());
            }
            if confirm.is_empty() {
                ui.execute(title.clone(), kind.clone(), args, app.clone());
                return;
            }
            let dlg = gtk::AlertDialog::builder()
                .modal(true)
                .message(&title)
                .detail(&confirm)
                .buttons(["取消", "确认"])
                .cancel_button(0)
                .default_button(0)
                .build();
            let (title, kind, owner) = (title.clone(), kind.clone(), ui.clone());
            let app = app.clone();
            dlg.choose(Some(&ui.win), None::<&gio::Cancellable>, move |r| {
                if r == Ok(1) {
                    owner.execute(title, kind, args, app);
                }
            });
        });
        parent.append(&button);
    }
    fn render(self: &Rc<Self>) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let query = self.query.text().trim().to_lowercase();
        let mut group = "";
        let mut section = gtk::Box::new(Vertical, 0);
        let rows = self.rows.borrow();
        for v in rows.iter() {
            let field = |k: &str| v[k].as_str().unwrap_or_default();
            if !query.is_empty()
                && !["title", "desc", "key", "status", "group"]
                    .iter()
                    .any(|k| field(k).to_lowercase().contains(&query))
            {
                continue;
            }
            if field("group") != group {
                group = field("group");
                self.body.append(&label(group, "section"));
                section = gtk::Box::new(Vertical, 0);
                section.add_css_class("group");
                self.body.append(&section);
            } else {
                section.append(&gtk::Separator::new(Horizontal));
            }
            let line = gtk::Box::new(Horizontal, 12);
            line.add_css_class("line");
            let ico = field("icon");
            if !ico.is_empty() {
                line.append(&glyph(
                    ico,
                    if PAGES[self.page.get()].0 == "apps" {
                        32
                    } else {
                        22
                    },
                ));
            }
            let info = gtk::Box::new(Vertical, 4);
            info.set_hexpand(true);
            info.append(&label(field("title"), "name"));
            let desc = label(field("desc"), "caption");
            desc.set_max_width_chars(48);
            info.append(&desc);
            line.append(&info);
            let status = field("status");
            if !status.is_empty() {
                let state = label(status, "badge");
                state.set_valign(gtk::Align::Center);
                state.set_wrap(false);
                state.add_css_class(match status {
                    "已启用" | "已添加" | "已适配" | "允许加载" | "运行中" => {
                        "good"
                    }
                    "失败" | "异常待确认" | "待确认" | "无法连接" => "warn",
                    _ => "muted",
                });
                line.append(&state);
            }
            let actions = v["actions"].as_array().unwrap();
            let menu_label = field("menu");
            let mut choices = actions.iter();
            if menu_label.is_empty()
                && let Some(a) = choices.next()
            {
                self.button(v, a, &line, None);
            }
            if choices.len() > 0 {
                let pop = gtk::Popover::new();
                let list = gtk::Box::new(Vertical, 3);
                for a in choices {
                    self.button(v, a, &list, Some(&pop));
                }
                pop.set_child(Some(&list));
                let menu = gtk::MenuButton::builder()
                    .popover(&pop)
                    .valign(gtk::Align::Center)
                    .build();
                if menu_label.is_empty() {
                    menu.set_icon_name("view-more-symbolic");
                    menu.set_tooltip_text(Some("更多操作"));
                    menu.add_css_class("flat");
                } else {
                    menu.set_label(menu_label);
                }
                line.append(&menu);
            }
            section.append(&line);
        }
        if group.is_empty() {
            self.body.append(&label("没有匹配的项目", "section"));
        }
    }
    fn open(self: &Rc<Self>, i: usize) {
        self.page.set(i);
        self.rows.borrow_mut().clear();
        self.query.set_text("");
        self.scroll.vadjustment().set_value(0.);
        self.title.set_label(PAGES[i].1);
        self.sub.set_label(PAGES[i].3);
        self.render();
        self.fetch(String::new(), None);
    }
}

fn build(app: &gtk::Application) -> Rc<Ui> {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title("桌面外观管理器")
        .default_width(1000)
        .default_height(714)
        .width_request(810)
        .height_request(520)
        .icon_name("local.cosmic.Appearance")
        .build();
    let main = gtk::Box::new(Horizontal, 0);
    let side = gtk::Box::new(Vertical, 12);
    side.add_css_class("rail");
    side.set_size_request(225, -1);
    let brand = gtk::Box::new(Horizontal, 10);
    brand.add_css_class("brand");
    // Rasterize the embedded SVG above the largest common display scale.
    // A BytesIcon may be decoded at logical size and then stretched on HiDPI.
    let svg = glib::Bytes::from_static(include_bytes!("../local.cosmic.Appearance.svg"));
    let picture = match gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &gio::MemoryInputStream::from_bytes(&svg),
        184,
        184,
        true,
        None::<&gio::Cancellable>,
    ) {
        Ok(px) => gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&px))),
        Err(_) => gtk::Image::from_icon_name("local.cosmic.Appearance"),
    };
    picture.set_pixel_size(46);
    brand.append(&picture);
    brand.append(&label("DAM", "logo"));
    side.append(&brand);
    let subtitle = label("Desktop Appearance Manager", "subtitle");
    subtitle.set_wrap(false);
    side.append(&subtitle);
    let nav = gtk::ListBox::new();
    nav.add_css_class("navigation-sidebar");
    nav.set_vexpand(true);
    for (_, title, icon, _) in PAGES {
        let entry = gtk::Box::new(Horizontal, 12);
        entry.add_css_class("entry");
        entry.append(&glyph(icon, 18));
        entry.append(&label(title, "navname"));
        nav.append(&entry);
    }
    side.append(&nav);
    let status = gtk::Box::new(Horizontal, 6);
    status.add_css_class("foot");
    let busy = gtk::Spinner::new();
    status.append(&busy);
    let note = label("", "caption");
    note.set_max_width_chars(13);
    status.append(&note);
    side.append(&status);
    main.append(&side);
    main.append(&gtk::Separator::new(Vertical));
    let content = gtk::Box::new(Vertical, 0);
    content.set_hexpand(true);
    let head = gtk::Box::new(Vertical, 8);
    head.add_css_class("heading");
    let bar = gtk::Box::new(Horizontal, 8);
    let title = label("", "title");
    title.set_hexpand(true);
    bar.append(&title);
    let query = gtk::SearchEntry::builder()
        .placeholder_text("搜索本页")
        .width_request(168)
        .build();
    bar.append(&query);
    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("重新读取当前设置")
        .build();
    refresh.add_css_class("flat");
    bar.append(&refresh);
    head.append(&bar);
    let sub = label("", "caption");
    head.append(&sub);
    content.append(&head);
    let body = gtk::Box::new(Vertical, 0);
    body.add_css_class("body");
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&body)
        .build();
    content.append(&scroll);
    main.append(&content);
    win.set_child(Some(&main));
    let ui = Rc::new(Ui {
        win,
        nav,
        query,
        refresh,
        title,
        sub,
        scroll,
        body,
        note,
        busy,
        page: Cell::new(0),
        rows: RefCell::new(Vec::new()),
    });
    let weak = Rc::downgrade(&ui);
    ui.nav.connect_row_selected(move |_, r| {
        if let (Some(u), Some(r)) = (weak.upgrade(), r) {
            u.open(r.index() as usize)
        }
    });
    let weak = Rc::downgrade(&ui);
    ui.query.connect_search_changed(move |_| {
        if let Some(u) = weak.upgrade() {
            u.scroll.vadjustment().set_value(0.);
            u.render()
        }
    });
    let weak = Rc::downgrade(&ui);
    ui.refresh.connect_clicked(move |_| {
        if let Some(u) = weak.upgrade() {
            u.fetch(String::new(), None)
        }
    });
    ui.nav.select_row(ui.nav.row_at_index(0).as_ref());
    ui
}
fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("local.cosmic.Appearance")
        .build();
    app.connect_startup(|app| {
        theme::install(app, include_str!("style.css"));
    });
    let active = RefCell::new(None::<Rc<Ui>>);
    app.connect_activate(move |app| {
        if app.active_window().is_none() {
            active.replace(Some(build(app)));
        }
        if let Some(ui) = active.borrow().as_ref() {
            ui.win.present();
        }
    });
    app.run()
}
