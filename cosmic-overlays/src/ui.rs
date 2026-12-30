use crate::{
    providers::{self, App, Mode},
    results::Row,
    settings::{self, History},
};
use gtk::{
    Align,
    Orientation::{Horizontal, Vertical},
    gdk, gio, glib,
    prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

pub struct Panel {
    pub grid: bool,
    pub win: gtk::ApplicationWindow,
    pub panel: gtk::Box,
    pub entry: gtk::Entry,
    pub body: gtk::Box,
    pub scroll: gtk::ScrolledWindow,
    pub tiles: gtk::Grid,
    pub status: gtk::Label,
    pub choose: gtk::Button,
    pub icon: gtk::Image,
    pub options: gtk::Box,
    pub count: gtk::Label,
    pub less: gtk::Button,
    pub more: gtk::Button,
    pub history: History,
    pub apps: RefCell<Vec<App>>,
    pub rows: RefCell<Vec<Row>>,
    pub menu: RefCell<Option<gtk::Popover>>,
    pub buttons: RefCell<Vec<gtk::Button>>,
    pub textures: RefCell<std::collections::HashMap<(usize, i32, i32), gdk::Texture>>,
    pub scale: Cell<i32>,
    pub selected: Cell<Mode>,
    pub picking: Cell<bool>,
    pub index: Cell<Option<usize>>,
    pub timer: RefCell<Option<glib::SourceId>>,
    pub job: RefCell<Option<gio::Subprocess>>,
    pub viewport: Cell<(i32, i32)>,
    pub row_height: Cell<i32>,
    pub suggested: Cell<bool>,
    pub anchor: Cell<i32>,
    pub monitor: gio::AppInfoMonitor,
    composing: Cell<bool>,
    shown: Cell<Option<Instant>>,
    css: gtk::CssProvider,
    previous: RefCell<String>,
    refresh_id: RefCell<Option<glib::SourceId>>,
    generation: Cell<u64>,
    dirty: Cell<bool>,
}

pub fn button() -> gtk::Button {
    gtk::Button::builder()
        .focusable(false)
        .can_focus(false)
        .build()
}
pub fn image(name: &str, size: i32) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(name);
    icon.set_pixel_size(size);
    icon
}
pub fn label(text: &str, name: &str) -> gtk::Label {
    let w = gtk::Label::new(Some(text));
    w.set_widget_name(name);
    w.set_xalign(0.0);
    w
}

impl Panel {
    pub fn new(app: &gtk::Application, grid: bool, name: &'static str) -> Rc<Self> {
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .title(if grid {
                "应用程序"
            } else {
                "COSMIC Search Light"
            })
            .build();
        win.set_widget_name(if grid { "app-grid" } else { "search-light" });
        win.init_layer_shell();
        win.set_namespace(Some(name));
        win.set_layer(Layer::Overlay);
        win.set_keyboard_mode(KeyboardMode::Exclusive);
        win.set_exclusive_zone(-1);
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            win.set_anchor(edge, true)
        }
        let display = gtk::prelude::WidgetExt::display(&win);
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &css, 850);
        let outer = gtk::Box::new(Vertical, 0);
        win.set_child(Some(&outer));
        let panel = gtk::Box::new(Vertical, 0);
        panel.set_widget_name(if grid { "grid-panel" } else { "panel" });
        panel.set_halign(Align::Center);
        panel.set_valign(Align::Start);
        outer.append(&panel);
        let entry = gtk::Entry::builder()
            .has_frame(false)
            .max_length(2048)
            .width_chars(1)
            .build();
        let choose = button();
        choose.set_widget_name("choose");
        choose.set_tooltip_text(Some("选择搜索范围  Tab"));
        let icon = image("edit-find-symbolic", 24);
        let icons = gtk::Box::new(Horizontal, 4);
        icons.append(&icon);
        icons.append(&image("pan-down-symbolic", 12));
        choose.set_child(Some(&icons));
        choose.set_valign(Align::Center);
        if grid {
            entry.set_primary_icon_name(Some("edit-find-symbolic"));
            entry.set_placeholder_text(Some("搜索应用程序"));
            entry.set_halign(Align::Center);
            entry.set_height_request(60);
            panel.append(&entry)
        } else {
            let head = gtk::Box::new(Horizontal, 12);
            head.set_widget_name("head");
            head.append(&choose);
            entry.set_hexpand(true);
            head.append(&entry);
            let hint = label("Tab", "key");
            hint.set_valign(Align::Center);
            head.append(&hint);
            panel.append(&head)
        }
        let body = gtk::Box::new(Vertical, 0);
        panel.append(&body);
        if !grid {
            body.append(&gtk::Separator::new(Horizontal));
        }
        let status = label("", "status");
        status.set_xalign(0.5);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        body.append(&status);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .focusable(false)
            .build();
        let tiles = gtk::Grid::builder()
            .column_homogeneous(true)
            .hexpand(true)
            .valign(Align::Start)
            .build();
        scroll.set_child(Some(&tiles));
        body.append(&scroll);
        let options = gtk::Box::new(Horizontal, 8);
        options.set_widget_name("options");
        let caption = label("常用应用数量", "name");
        caption.set_hexpand(true);
        options.append(&caption);
        let count = label("7", "name");
        count.set_width_chars(2);
        count.set_xalign(0.5);
        let less = button();
        let more = button();
        for (b, text) in [(&less, "−"), (&more, "+")] {
            b.set_label(text);
            b.add_css_class("step")
        }
        options.append(&less);
        options.append(&count);
        options.append(&more);
        options.set_tooltip_text(Some("← → 调整数量，设为 0 关闭常用应用"));
        if !grid {
            body.append(&options)
        }
        let (size, scale) = display
            .monitors()
            .item(0)
            .and_downcast::<gdk::Monitor>()
            .map(|m| {
                let r = m.geometry();
                ((r.width(), r.height()), m.scale_factor())
            })
            .unwrap_or(((1280, 800), 1));
        win.set_default_size(size.0, size.1);
        let ui = Rc::new(Self {
            grid,
            win,
            panel,
            entry,
            body,
            scroll,
            tiles,
            status,
            choose,
            icon,
            options,
            count,
            less,
            more,
            history: History::new(),
            apps: RefCell::default(),
            rows: RefCell::default(),
            menu: RefCell::default(),
            buttons: RefCell::default(),
            textures: RefCell::default(),
            scale: Cell::new(scale),
            selected: Cell::new(Mode::All),
            picking: Cell::new(false),
            index: Cell::default(),
            timer: RefCell::default(),
            job: RefCell::default(),
            viewport: Cell::new(size),
            anchor: Cell::new(0),
            row_height: Cell::new(1),
            suggested: Cell::new(false),
            composing: Cell::new(false),
            shown: Cell::default(),
            css,
            previous: RefCell::default(),
            monitor: gio::AppInfoMonitor::get(),
            refresh_id: RefCell::default(),
            generation: Cell::new(0),
            dirty: Cell::new(false),
        });
        ui.theme(false);
        ui.bind();
        ui.reload();
        ui
    }
    fn theme(&self, plain: bool) {
        settings::apply(
            &self.panel,
            self.grid,
            plain,
            &self.css,
            &mut self.previous.borrow_mut(),
        );
    }
    fn bind(self: &Rc<Self>) {
        let ui = self;
        self.win.connect_close_request(glib::clone!(
            #[weak]
            ui,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                ui.hide();
                glib::Propagation::Stop
            }
        ));
        self.win.connect_scale_factor_notify(glib::clone!(
            #[weak]
            ui,
            move |w| {
                if ui.grid && ui.scale.replace(w.scale_factor()) != w.scale_factor() {
                    ui.textures.borrow_mut().clear();
                    ui.redraw();
                }
            }
        ));
        self.win.connect_realize(glib::clone!(
            #[weak]
            ui,
            move |w| {
                if let Some(surface) = w.surface() {
                    surface.connect_layout(glib::clone!(
                        #[weak]
                        ui,
                        move |_, width, height| {
                            if width > 150
                                && height > 150
                                && ui.viewport.replace((width, height)) != (width, height)
                            {
                                ui.reanchor();
                                ui.redraw();
                            }
                        }
                    ));
                }
            }
        ));
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(glib::clone!(
            #[weak]
            ui,
            move |gesture, _, x, y| {
                if let Some(r) = ui.panel.compute_bounds(&ui.win)
                    && !r.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))
                {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    ui.hide()
                }
            }
        ));
        self.win.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            ui,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| ui.key(key, state).into()
        ));
        self.win.add_controller(keys);
        if let Some(text) = self.entry.delegate().and_downcast::<gtk::Text>() {
            text.connect_preedit_changed(glib::clone!(
                #[weak]
                ui,
                move |_, pre| ui.composing.set(!pre.is_empty())
            ));
        }
        self.entry.connect_changed(glib::clone!(
            #[weak]
            ui,
            move |_| ui.changed()
        ));
        self.entry.connect_activate(glib::clone!(
            #[weak]
            ui,
            move |_| ui.launch(ui.index.get().unwrap_or(0))
        ));
        self.choose.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| ui.modes()
        ));
        for (button, step) in [(&self.less, -1), (&self.more, 1)] {
            button.connect_clicked(glib::clone!(
                #[weak]
                ui,
                move |_| ui.adjust(step)
            ));
        }
        self.monitor.connect_changed(glib::clone!(
            #[weak]
            ui,
            move |_| ui.invalidate()
        ));
        gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(&self.win)).connect_changed(
            glib::clone!(
                #[weak]
                ui,
                move |_| ui.invalidate()
            ),
        );
    }
    pub fn remove_icon(self: &Rc<Self>, id: &str) {
        // Don't wait for GIO's catalog change. Invalidate index-based work
        // before compacting the grid and keep the current search and row.
        self.close_menu();
        self.generation.set(self.generation.get() + 1);
        self.apps.borrow_mut().retain(|a| a.id != id);
        self.textures.borrow_mut().clear();
        let scroll = self.scroll.vadjustment();
        let y = scroll.value();
        self.changed();
        scroll.set_value(y);
        self.entry.grab_focus_without_selecting();
        self.invalidate();
    }

    fn invalidate(self: &Rc<Self>) {
        self.dirty.set(true);
        if self.refresh_id.borrow().is_some() {
            return;
        }
        let ui = self;
        let id = glib::timeout_add_local_once(
            Duration::from_millis(350),
            glib::clone!(
                #[weak]
                ui,
                move || {
                    ui.refresh_id.take();
                    if ui.dirty.get() && !ui.win.is_visible() {
                        ui.reload()
                    }
                }
            ),
        );
        self.refresh_id.replace(Some(id));
    }
    fn reload(self: &Rc<Self>) {
        self.dirty.set(false);
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.textures.borrow_mut().clear();
        self.apps.replace(providers::catalog());
        self.reanchor();
        self.changed();
        let han = providers::han_names(&self.apps.borrow());
        if han.is_empty() {
            return;
        }
        let Ok(job) = gio::Subprocess::newv(
            &[
                "uconv".as_ref(),
                "-x".as_ref(),
                "Han-Latin; Latin-ASCII; Lower".as_ref(),
            ],
            gio::SubprocessFlags::STDIN_PIPE
                | gio::SubprocessFlags::STDOUT_PIPE
                | gio::SubprocessFlags::STDERR_SILENCE,
        ) else {
            return;
        };
        let input = han
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let ui = self;
        job.communicate_utf8_async(
            Some(input),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak]
                ui,
                move |r| {
                    if ui.generation.get() == generation
                        && let Ok((Some(latin), _)) = r
                    {
                        providers::apply_pinyin(&mut ui.apps.borrow_mut(), &han, &latin);
                        if !ui.picking.get() && !ui.entry.text().is_empty() {
                            ui.changed()
                        }
                    }
                }
            ),
        );
    }
    pub fn toggle(self: &Rc<Self>, plain: bool) {
        if self.win.is_visible() {
            if !self.grid
                || self
                    .shown
                    .get()
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(250))
            {
                self.hide()
            }
            return;
        }
        self.theme(plain);
        if self.dirty.get() {
            self.reload()
        } else if !self.grid {
            self.changed()
        }
        self.shown.set(Some(Instant::now()));
        self.win.present();
        self.entry.grab_focus_without_selecting();
    }
    pub fn input(self: &Rc<Self>, text: &str) {
        if !self.win.is_visible() {
            self.toggle(false)
        }
        self.entry.set_text(&format!("{}{text}", self.entry.text()));
        self.entry.set_position(-1);
    }
    pub fn hide(self: &Rc<Self>) {
        if !self.win.is_visible() {
            return;
        }
        self.close_menu();
        self.win.set_visible(false);
        self.stop_search();
        self.entry.reset_im_context();
        self.composing.set(false);
        self.selected.set(Mode::All);
        if !self.entry.text().is_empty() {
            self.entry.set_text("")
        } else if self.grid {
            self.select(None);
            self.scroll.vadjustment().set_value(0.)
        } else {
            self.changed()
        }
        if self.dirty.get() {
            self.invalidate()
        }
    }
    fn key(self: &Rc<Self>, k: gdk::Key, state: gdk::ModifierType) -> bool {
        use gdk::Key;
        if k == Key::space
            && ((self.grid && state.intersects(gdk::ModifierType::SUPER_MASK))
                || (!self.grid && state.intersects(gdk::ModifierType::ALT_MASK)))
        {
            self.toggle(false);
            return true;
        }
        if self
            .menu
            .borrow()
            .as_ref()
            .is_some_and(|menu| menu.is_visible())
        {
            return false;
        }
        if self.composing.get() {
            return false;
        }
        if k == Key::Escape {
            if self.grid {
                self.hide()
            } else if self.picking.get() {
                self.changed()
            } else if !self.entry.text().is_empty() {
                self.entry.set_text("")
            } else {
                self.hide()
            }
            return true;
        }
        if !self.grid && matches!(k, Key::Tab | Key::ISO_Left_Tab) {
            self.modes();
            return true;
        }
        if self.picking.get() && matches!(k, Key::Left | Key::Right) {
            self.adjust(if k == Key::Left { -1 } else { 1 });
            return true;
        }
        let delta = match k {
            Key::Up | Key::KP_Up => {
                if self.grid {
                    -10
                } else {
                    -1
                }
            }
            Key::Down | Key::KP_Down => {
                if self.grid {
                    10
                } else {
                    1
                }
            }
            Key::Left | Key::Right if self.grid && self.entry.text().is_empty() => {
                if k == Key::Left { -1 } else { 1 }
            }
            _ => return false,
        };
        let len = self.rows.borrow().len() as i32;
        if len > 0 {
            let i = self.index.get().map(|n| n as i32 + delta).unwrap_or(0);
            self.select(Some(if self.grid {
                i.clamp(0, len - 1)
            } else {
                i.rem_euclid(len)
            } as usize))
        }
        true
    }
}
