use crate::{
    providers::{self, MODES, Mode, themed},
    ui::{Panel, button, label},
};
use gtk::{
    Orientation::{Horizontal, Vertical},
    gio, glib, pango,
    prelude::*,
};
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::PathBuf, rc::Rc, time::Duration};

#[derive(Clone)]
enum Action {
    App(usize),
    File(PathBuf),
    Run(Vec<String>),
    Copy(String),
    Pick(Mode),
}
#[derive(Clone)]
pub struct Row {
    title: String,
    source: String,
    detail: String,
    icon: gio::Icon,
    action: Action,
}

fn dimensions((w, h): (i32, i32), n: usize) -> (i32, i32, i32, i32) {
    let cell = ((w - 68) / 10).clamp(1, 120);
    let width = cell * 10 + 36;
    let room = (h * 4 / 5 - 96).max(1);
    let mut icon = ((cell * 55 + 50) / 100).min(cell - 14).clamp(16, 64);
    let pref = icon + 68;
    let mut cap = ((room + pref / 2) / pref).max(1);
    if cap > 1 && room / cap < icon + 56 {
        cap -= 1
    }
    let row = (pref + 8).min(room / cap);
    icon = icon.min((row - 56).max(16));
    (
        width,
        96 + row * (n.div_ceil(10) as i32).clamp(1, cap),
        row,
        icon,
    )
}

// Keep textures at the output's physical size, not the theme's original PNG size.
fn grid_icon(panel: &Panel, row: &Row, size: i32) -> gtk::Image {
    let Action::App(i) = row.action else {
        return gtk::Image::from_gicon(&row.icon);
    };
    let scale = panel.scale.get();
    let key = (i, size, scale);
    if let Some(t) = panel.textures.borrow().get(&key) {
        return gtk::Image::from_paintable(Some(t));
    }
    let theme = gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(&panel.win));
    let paint = theme.lookup_by_gicon(
        &row.icon,
        size,
        scale,
        gtk::TextDirection::None,
        gtk::IconLookupFlags::empty(),
    );
    if !paint.is_symbolic()
        && let Some(path) = paint.file().and_then(|f| f.path())
        && let Ok(pix) =
            gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, size * scale, size * scale, true)
    {
        let t = gtk::gdk::Texture::for_pixbuf(&pix);
        let img = gtk::Image::from_paintable(Some(&t));
        if panel.textures.borrow().len() < 128 {
            panel.textures.borrow_mut().insert(key, t);
        }
        return img;
    }
    gtk::Image::from_gicon(&row.icon)
}

fn grid_item(panel: &Panel, b: &gtk::Button, row: &Row, width: i32, height: i32, size: i32) {
    let content = gtk::Box::new(Vertical, 8);
    content.set_margin_top(((height - size - 48) / 2).max(4));
    let icon = grid_icon(panel, row, size);
    icon.set_pixel_size(size);
    content.append(&icon);
    let caption = label(&row.title, "caption");
    caption.set_ellipsize(pango::EllipsizeMode::End);
    caption.set_max_width_chars(1);
    caption.set_xalign(0.5);
    caption.set_yalign(0.);
    caption.set_vexpand(true);
    caption.set_margin_start(8);
    caption.set_margin_end(8);
    caption.set_justify(gtk::Justification::Center);
    let hover = gtk::EventControllerMotion::new();
    hover.connect_enter(glib::clone!(
        #[weak]
        caption,
        move |_, _, _| {
            if !caption.layout().is_ellipsized() {
                return;
            }
            let layout = caption.create_pango_layout(Some(&caption.text()));
            layout.set_width((width - 16) * pango::SCALE);
            layout.set_wrap(pango::WrapMode::WordChar);
            let (_, h) = layout.pixel_size();
            let a = pango::AttrList::new();
            a.insert(pango::AttrFloat::new_scale(
                (caption.height() as f64 / h.max(1) as f64).min(1.),
            ));
            caption.set_attributes(Some(&a));
            caption.set_wrap_mode(pango::WrapMode::WordChar);
            caption.set_wrap(true);
            caption.set_ellipsize(pango::EllipsizeMode::None);
        }
    ));
    hover.connect_leave(glib::clone!(
        #[weak]
        caption,
        move |_| {
            caption.set_wrap(false);
            caption.set_attributes(None);
            caption.set_ellipsize(pango::EllipsizeMode::End);
        }
    ));
    b.add_controller(hover);
    content.append(&caption);
    b.set_child(Some(&content));
}
fn light_item(b: &gtk::Button, r: &Row) {
    b.add_css_class("row");
    let line = gtk::Box::new(Horizontal, 12);
    line.set_margin_start(13);
    line.set_margin_end(15);
    let image = gtk::Image::from_gicon(&r.icon);
    if matches!(r.action, Action::Pick(_)) {
        image.set_pixel_size(22);
        image.set_widget_name("mode")
    } else {
        image.set_pixel_size(32)
    }
    line.append(&image);
    let names = gtk::Box::new(Vertical, 0);
    names.set_valign(gtk::Align::Center);
    names.set_hexpand(true);
    for (text, name, truncate) in [
        (&r.title, "name", pango::EllipsizeMode::End),
        (&r.detail, "detail", pango::EllipsizeMode::Middle),
    ] {
        if text.is_empty() {
            continue;
        }
        let l = label(text, name);
        l.set_single_line_mode(true);
        l.set_ellipsize(truncate);
        l.set_max_width_chars(36);
        names.append(&l)
    }
    line.append(&names);
    line.append(&label(&r.source, "source"));
    let enter = label("↵", "enter");
    enter.set_opacity(0.);
    line.append(&enter);
    b.set_child(Some(&line));
}
fn mark(b: &gtk::Button, on: bool) {
    if on {
        b.add_css_class("chosen")
    } else {
        b.remove_css_class("chosen")
    }
    if let Some(last) = b.child().and_then(|c| c.last_child())
        && last.widget_name() == "enter"
    {
        last.set_opacity(if on { 1. } else { 0. })
    }
}

impl Panel {
    pub fn reanchor(&self) {
        // Recompute on catalog or display changes only. Search results never move the entry.
        let (w, h) = self.viewport.get();
        let top = if self.grid {
            let count = self.apps.borrow().iter().filter(|a| !a.settings).count();
            (h - dimensions((w, h), count).1) / 2
        } else {
            (h * 3 / 10).min(h - 7 * 54 - 116).max(16)
        };
        self.anchor.set(top);
        self.panel.set_margin_top(top)
    }
    fn app_row(&self, i: usize, suggested: bool) -> Row {
        let apps = self.apps.borrow();
        let a = &apps[i];
        let display = gtk::prelude::WidgetExt::display(&self.win);
        let theme = gtk::IconTheme::for_display(&display);
        let icon = if theme.has_gicon(&a.icon) {
            a.icon.clone()
        } else {
            let name = a.id.trim_end_matches(".desktop");
            let mut names = vec![
                name.to_owned(),
                name.to_lowercase(),
                name.rsplit('.').next().unwrap_or(name).to_lowercase(),
            ];
            if let Some(icon) = a.icon.downcast_ref::<gio::ThemedIcon>() {
                for n in icon.names() {
                    if let Some(stem) = std::path::Path::new(n.as_str()).file_stem() {
                        names.push(stem.to_string_lossy().into_owned())
                    }
                }
            }
            names.push("application-x-executable".into());
            gio::ThemedIcon::from_names(&names.iter().map(String::as_str).collect::<Vec<_>>())
                .upcast()
        };
        Row {
            title: a.title.clone(),
            source: if suggested {
                "常用应用"
            } else if a.settings {
                "系统设置"
            } else {
                "应用"
            }
            .into(),
            detail: String::new(),
            icon,
            action: Action::App(i),
        }
    }
    pub fn stop_search(&self) {
        if let Some(id) = self.timer.take() {
            id.remove()
        }
        if let Some(job) = self.job.take() {
            job.force_exit()
        }
    }
    pub fn changed(self: &Rc<Self>) {
        self.stop_search();
        self.picking.set(false);
        self.choose.remove_css_class("active");
        let text = self.entry.text();
        let q = text.trim();
        if self.grid {
            let apps = self.apps.borrow();
            let ids = if q.is_empty() {
                apps.iter()
                    .enumerate()
                    .filter_map(|(i, a)| (!a.settings).then_some(i))
                    .collect()
            } else {
                providers::matches(&apps, q, true)
            };
            self.suggested.set(false);
            self.render(
                ids.into_iter().map(|i| self.app_row(i, false)).collect(),
                "没有匹配的应用",
                (!q.is_empty()).then_some(0),
            );
            return;
        }
        let (mode, q) = providers::parse(&text, self.selected.get());
        let m = &MODES[mode as usize];
        self.icon.set_icon_name(Some(m.2));
        self.entry.set_placeholder_text(Some(if mode == Mode::All {
            "搜索应用、文件或计算…"
        } else {
            m.1
        }));
        self.suggested.set(q.is_empty());
        if q.is_empty() {
            let rows = if matches!(mode, Mode::All | Mode::Apps) {
                self.history
                    .top(&self.apps.borrow())
                    .into_iter()
                    .map(|i| self.app_row(i, true))
                    .collect()
            } else {
                vec![]
            };
            self.render(rows, "", Some(0));
            return;
        }
        let mut rows = vec![];
        let mut status = "没有找到匹配的结果";
        if mode == Mode::Run {
            if let Some(args) = providers::command(q) {
                rows.push(Row {
                    title: q.into(),
                    source: "运行".into(),
                    detail: String::new(),
                    icon: themed("utilities-terminal"),
                    action: Action::Run(args),
                })
            } else {
                status = "请输入程序名称"
            }
        }
        if matches!(mode, Mode::All | Mode::Calc) {
            if let Some(n) = providers::calculate(q) {
                rows.push(Row {
                    title: n.clone(),
                    source: "回车复制".into(),
                    detail: String::new(),
                    icon: themed("accessories-calculator"),
                    action: Action::Copy(n),
                })
            } else if mode == Mode::Calc {
                status = "请输入有效的算式"
            }
        }
        if matches!(mode, Mode::All | Mode::Apps) {
            rows.extend(
                providers::matches(&self.apps.borrow(), q, false)
                    .into_iter()
                    .take(12)
                    .map(|i| self.app_row(i, false)),
            );
        }
        if mode == Mode::Files
            || (mode == Mode::All && !rows.iter().any(|r| matches!(r.action, Action::Copy(_))))
        {
            let query = q.to_owned();
            let ui = self;
            let delay = if mode == Mode::Files { 120 } else { 220 };
            let timer = glib::timeout_add_local_once(
                Duration::from_millis(delay),
                glib::clone!(
                    #[weak]
                    ui,
                    move || {
                        ui.timer.take();
                        ui.search_files(&query)
                    }
                ),
            );
            self.timer.replace(Some(timer));
            status = "正在搜索文件…";
        }
        self.render(rows, status, Some(0));
    }
    fn search_files(self: &Rc<Self>, query: &str) {
        let home = glib::home_dir();
        let Some(job) = providers::files(query, &home).and_then(|args| {
            gio::Subprocess::newv(
                &args.iter().map(|x| x.as_os_str()).collect::<Vec<_>>(),
                gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
            )
            .ok()
        }) else {
            self.render(vec![], "请检查文件名、目录和 fd-find", None);
            return;
        };
        self.job.replace(Some(job.clone()));
        let ui = self;
        let running = job.clone();
        job.communicate_async(
            None,
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak]
                ui,
                move |res| {
                    if ui.job.borrow().as_ref() != Some(&running) {
                        return;
                    }
                    ui.job.take();
                    let mut rows = ui.rows.borrow().clone();
                    let mut msg = "无法搜索，请检查目录或表达式";
                    if let Ok((Some(bytes), _)) = res
                        && running.is_successful()
                    {
                        msg = "没有找到匹配的结果";
                        for raw in bytes.split(|&c| c == 0).filter(|s| !s.is_empty()).take(12) {
                            let p = PathBuf::from(OsStr::from_bytes(raw));
                            let folder = raw.ends_with(b"/");
                            let icon = if folder {
                                themed("folder")
                            } else {
                                let (ty, _) = gio::content_type_guess(Some(&p), None::<&[u8]>);
                                gio::content_type_get_icon(&ty)
                            };
                            let parent = p.parent().unwrap_or(&home);
                            let detail = parent
                                .strip_prefix(&home)
                                .map(|s| format!("~/{}", s.display()))
                                .unwrap_or_else(|_| parent.display().to_string());
                            rows.push(Row {
                                title: p
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string(),
                                detail,
                                source: if folder { "文件夹" } else { "文件" }.into(),
                                icon,
                                action: Action::File(p),
                            });
                        }
                    }
                    ui.render(rows, msg, ui.index.get().or(Some(0)))
                }
            ),
        );
    }
    pub fn redraw(self: &Rc<Self>) {
        let rows = self.rows.borrow().clone();
        self.render(rows, &self.status.text(), self.index.get())
    }
    fn render(self: &Rc<Self>, rows: Vec<Row>, empty: &str, selection: Option<usize>) {
        let n = rows.len();
        let (w, h) = self.viewport.get();
        let (width, height, row, icon) = dimensions((w, h), n);
        self.close_menu();
        self.buttons.borrow_mut().clear();
        while let Some(c) = self.tiles.first_child() {
            self.tiles.remove(&c)
        }
        self.status.set_text(if n == 0 { empty } else { "" });
        self.status.set_visible(n == 0 && !empty.is_empty());
        self.scroll.set_visible(n != 0);
        self.body.set_visible(n > 0 || !empty.is_empty());
        self.options.set_visible(self.picking.get());
        let cols = if self.grid { 10 } else { 1 };
        let row = if self.grid {
            self.entry.set_width_request((width - 36).min(420));
            self.panel.set_size_request(width, height);
            self.scroll.set_height_request(height - 96);
            row
        } else {
            self.panel.set_width_request((w - 48).clamp(250, 648));
            let mut limit = ((h - self.anchor.get() - 116) / 54).max(1);
            if !self.suggested.get() {
                limit = limit.min(6)
            }
            if self.picking.get() {
                limit = (limit - 1).max(1)
            }
            self.scroll.set_height_request((n as i32).min(limit) * 54);
            54
        };
        self.row_height.set(row);
        let ui = self;
        for (i, r) in rows.iter().enumerate() {
            let b = button();
            b.set_height_request(row);
            b.set_hexpand(true);
            if self.grid {
                grid_item(self, &b, r, (width - 36) / 10, row, icon);
                if let Action::App(app) = r.action {
                    self.enable_menu(&b, self.apps.borrow()[app].id.clone());
                }
            } else {
                light_item(&b, r)
            }
            b.connect_clicked(glib::clone!(
                #[weak]
                ui,
                move |_| ui.launch(i)
            ));
            self.tiles
                .attach(&b, i as i32 % cols, i as i32 / cols, 1, 1);
            self.buttons.borrow_mut().push(b)
        }
        if (1..10).contains(&n) && self.grid {
            for i in n..10 {
                self.tiles
                    .attach(&gtk::Box::new(Vertical, 0), i as i32, 0, 1, 1)
            }
        }
        self.rows.replace(rows);
        self.index.set(None);
        self.scroll.vadjustment().set_value(0.);
        self.select(selection);
    }
    pub fn select(&self, i: Option<usize>) {
        let buttons = self.buttons.borrow();
        if let Some(old) = self.index.get().and_then(|n| buttons.get(n)) {
            mark(old, false)
        }
        self.index.set(i.filter(|&n| n < buttons.len()));
        if let Some(n) = self.index.get() {
            mark(&buttons[n], true);
            let h = self.row_height.get() as f64;
            let y = (if self.grid { n / 10 } else { n }) as f64 * h;
            self.scroll.vadjustment().clamp_page(y, y + h)
        }
    }
    pub fn modes(self: &Rc<Self>) {
        self.entry.grab_focus_without_selecting();
        if self.picking.get() {
            self.changed();
            return;
        }
        self.stop_search();
        self.picking.set(true);
        self.choose.add_css_class("active");
        self.adjust(0);
        let mode = providers::parse(&self.entry.text(), self.selected.get()).0;
        let rows = MODES
            .iter()
            .map(|&(m, title, icon, hint)| Row {
                title: title.into(),
                source: if m == mode { "✓" } else { hint }.into(),
                icon: themed(icon),
                detail: String::new(),
                action: Action::Pick(m),
            })
            .collect();
        self.render(rows, "", Some(mode as usize))
    }
    pub fn adjust(&self, delta: i32) {
        let n = (self.history.count() as i32 + delta).clamp(0, 50);
        if delta != 0 && !self.history.set(n as usize) {
            self.status.set_text("无法保存常用应用数量");
            self.status.set_visible(true);
            return;
        }
        self.count.set_text(&n.to_string());
        self.less.set_sensitive(n > 0);
        self.more.set_sensitive(n < 50)
    }
    pub fn launch(self: &Rc<Self>, i: usize) {
        let Some(row) = self.rows.borrow().get(i).cloned() else {
            return;
        };
        let display = gtk::prelude::WidgetExt::display(&self.win);
        let ctx = display.app_launch_context();
        let result = match row.action {
            Action::Pick(mode) => {
                let text = self.entry.text();
                let (_, q) = providers::parse(&text, self.selected.get());
                self.selected.set(mode);
                if text.as_str() != q {
                    self.entry.set_text(q)
                } else {
                    self.changed()
                }
                self.entry.grab_focus_without_selecting();
                self.entry.set_position(-1);
                return;
            }
            Action::App(n) => {
                let apps = self.apps.borrow();
                let a = &apps[n];
                a.info
                    .launch(&[], Some(&ctx))
                    .map(|_| {
                        if !self.grid && !self.suggested.get() {
                            self.history.record(&a.id)
                        }
                    })
                    .map_err(|e| e.to_string())
            }
            Action::File(p) => {
                gio::AppInfo::launch_default_for_uri(&gio::File::for_path(p).uri(), Some(&ctx))
                    .map_err(|e| e.to_string())
            }
            Action::Copy(s) => {
                display.clipboard().set_text(&s);
                Ok(())
            }
            Action::Run(args) => {
                let launcher = gio::SubprocessLauncher::new(
                    gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE,
                );
                launcher.set_cwd(glib::home_dir());
                launcher
                    .spawn(&args.iter().map(OsStr::new).collect::<Vec<_>>())
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        };
        if let Err(e) = result {
            self.stop_search();
            self.render(vec![], &e, None)
        } else {
            self.hide()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_geometry() {
        for size in [
            (800, 480),
            (1280, 800),
            (1024, 768),
            (1920, 1080),
            (1600, 900),
            (2880, 1440),
        ] {
            let (w, h, _, _) = dimensions(size, 63);
            if size.0 >= 1280 {
                assert_eq!(w, 1236);
            }
            let top = (size.1 - h) / 2;
            assert!(h <= size.1 * 4 / 5 && w <= size.0 - 32);
            for count in [0, 1, 10, 11, 62] {
                let (width, height, _, _) = dimensions(size, count);
                assert_eq!(width, w);
                assert!(top + height <= size.1 - top)
            }
        }
        assert_eq!(dimensions((1280, 800), 63), (1236, 640, 136, 64));
    }
}
