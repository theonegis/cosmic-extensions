// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    catalog::{self, Item},
    preview,
    rules::{self, Mode, Rule, Rules},
};
use gtk::{
    Orientation::{Horizontal, Vertical},
    glib, pango,
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
    rc::Rc,
};

fn backend_loaded() -> bool {
    let backend = glib::home_dir().join(".local/lib/blur-app-shell/cosmic-comp");
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
        })
        .any(|e| fs::read_link(e.path().join("exe")).is_ok_and(|exe| exe == backend))
}

fn container(orientation: gtk::Orientation, spacing: i32, margin: i32) -> gtk::Box {
    gtk::Box::builder()
        .orientation(orientation)
        .spacing(spacing)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build()
}

fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .wrap(true)
        .build();
    if !class.is_empty() {
        l.add_css_class(class)
    }
    l
}

#[path = "controls.rs"]
mod controls;

struct Slider {
    scale: gtk::Scale,
    value: gtk::Label,
}
impl Slider {
    fn append(parent: &gtk::Box, title: &str, min: f64, max: f64) -> Self {
        let strip = container(Horizontal, 10, 0);
        strip.append(
            &gtk::Label::builder()
                .label(title)
                .width_chars(12)
                .xalign(0.)
                .build(),
        );
        let scale = gtk::Scale::with_range(Horizontal, min, max, 1.);
        scale.set_hexpand(true);
        scale.set_round_digits(0);
        strip.append(&scale);
        let value = gtk::Label::builder().xalign(1.).width_chars(5).build();
        strip.append(&value);
        parent.append(&strip);
        Self { scale, value }
    }
}

struct Row {
    item: Item,
    widget: gtk::ListBoxRow,
    toggle: gtk::Switch,
}

impl Row {
    fn append(list: &gtk::ListBox, item: Item, rules: &Rules) -> Self {
        let widget = gtk::ListBoxRow::new();
        let body = container(Horizontal, 10, 6);
        widget.set_tooltip_text(Some(&item.id));
        let icon = gtk::Image::from_gicon(&item.icon);
        icon.set_pixel_size(28);
        body.append(&icon);
        let name = if item.shortcut.is_some() {
            item.title.trim_start_matches("COSMIC ")
        } else {
            &item.title
        };
        body.append(
            &gtk::Label::builder()
                .label(name)
                .xalign(0.)
                .hexpand(true)
                .ellipsize(pango::EllipsizeMode::End)
                .max_width_chars(18)
                .build(),
        );
        let enabled = rules.get(&item.id).unwrap_or(&item.default).enabled;
        let toggle = gtk::Switch::builder()
            .active(enabled)
            .valign(gtk::Align::Center)
            .build();
        toggle.set_tooltip_text(Some("磨砂效果"));
        body.append(&toggle);
        widget.set_child(Some(&body));
        list.append(&widget);
        Self {
            item,
            widget,
            toggle,
        }
    }
}

pub struct Settings {
    path: PathBuf,
    rules: RefCell<Rules>,
    loading: Cell<bool>,
    list: gtk::ListBox,
    search: gtk::SearchEntry,
    count: gtk::Label,
    rows: Vec<Row>,
    detail: gtk::Box,
    notice: gtk::Label,
    loaded: bool,
    native: bool,
    title: gtk::Label,
    identity: gtk::Label,
    cards: Vec<(Mode, gtk::ToggleButton)>,
    sample: gtk::Picture,
    strength: Slider,
    opacity: Slider,
    tip: gtk::Label,
    controls: controls::Controls,
    aliases: gtk::Box,
    alias: gtk::Entry,
    status: gtk::Label,
}

impl Settings {
    pub fn attach(window: &gtk::ApplicationWindow, path: PathBuf, rules: Rules) -> Rc<Self> {
        let root = container(Horizontal, 0, 0);
        window.set_child(Some(&root));
        let sidebar = container(Vertical, 8, 12);
        sidebar.set_width_request(292);
        root.append(&sidebar);
        root.append(&gtk::Separator::new(Vertical));
        let search = gtk::SearchEntry::builder()
            .placeholder_text("搜索应用名称或 ID")
            .build();
        sidebar.append(&search);
        let count = label("", "dim-label");
        sidebar.append(&count);
        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        list.set_placeholder(Some(&label("没有匹配的应用", "")));
        sidebar.append(
            &gtk::ScrolledWindow::builder()
                .vexpand(true)
                .child(&list)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let rows = catalog::applications()
            .into_iter()
            .map(|item| Row::append(&list, item, &rules))
            .collect();

        let detail = container(Vertical, 16, 24);
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&detail)
                .hexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .min_content_width(490)
                .build(),
        );
        let notice = label("", "dim-label");
        notice.set_visible(false);
        detail.append(&notice);
        let title = label("", "title-1");
        detail.append(&title);
        let identity = label("", "dim-label");
        identity.set_selectable(true);
        detail.append(&identity);
        let controls = controls::Controls::new(&detail);
        let group = container(Horizontal, 10, 0);
        group.set_homogeneous(true);
        detail.append(&group);
        let mut cards = Vec::new();
        let sample = gtk::Picture::new();
        for mode in Mode::ALL {
            let content = container(Vertical, 8, 3);
            let pic = match mode.preset() {
                Some((s, o)) => gtk::Picture::for_paintable(&preview::texture(s, o)),
                None => sample.clone(),
            };
            pic.set_can_shrink(true);
            pic.set_height_request(82);
            content.append(&pic);
            content.append(&gtk::Label::new(Some(mode.label())));
            let card = gtk::ToggleButton::builder().child(&content).build();
            group.append(&card);
            cards.push((mode, card));
        }
        let strength = Slider::append(&detail, "磨砂厚度", 1., 14.);
        let opacity = Slider::append(&detail, "玻璃不透明度", 20., 100.);
        let tip = label("", "dim-label");
        detail.append(&tip);
        let aliases = container(Vertical, 10, 0);
        detail.append(&aliases);
        aliases.append(&gtk::Separator::new(Horizontal));
        aliases.append(&label("额外匹配的窗口 ID", ""));
        let alias = gtk::Entry::builder()
            .placeholder_text("Wayland app_id 或 X11 WM_CLASS，多个用逗号分隔")
            .build();
        aliases.append(&alias);
        let status = label("", "");
        detail.append(&status);
        let state = Rc::new(Self {
            path,
            rules: RefCell::new(rules),
            loading: Cell::new(false),
            list,
            search,
            count,
            rows,
            detail,
            notice,
            loaded: backend_loaded(),
            native: glib::home_dir()
                .join(".local/bin/cosmic-native-blur")
                .is_file(),
            title,
            controls,
            identity,
            cards,
            sample,
            strength,
            opacity,
            tip,
            aliases,
            alias,
            status,
        });
        state.connect();
        state.connect_buttons();
        state.filter();
        // Only the window owns the state. Child callbacks use weak references.
        let owner = state.clone();
        window.connect_destroy(move |_| {
            let _ = &owner;
        });
        state
    }

    fn connect(self: &Rc<Self>) {
        self.list.set_header_func(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |row, previous| {
                let panel =
                    |row: &gtk::ListBoxRow| ui.rows[row.index() as usize].item.shortcut.is_some();
                if previous.is_some_and(|prev| panel(prev) == panel(row)) {
                    row.set_header(None::<&gtk::Widget>);
                } else {
                    let header = label(
                        if panel(row) {
                            "COSMIC 浮层"
                        } else {
                            "应用程序"
                        },
                        "heading",
                    );
                    header.set_margin_top(10);
                    header.set_margin_bottom(5);
                    header.set_margin_start(8);
                    row.set_header(Some(&header));
                }
            }
        ));
        self.list.set_filter_func(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            #[upgrade_or]
            false,
            move |row| ui
                .rows
                .get(row.index() as usize)
                .is_some_and(|row| ui.matches(row))
        ));
        self.list.connect_row_selected(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |_, _| ui.select()
        ));
        self.search.connect_search_changed(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |_| ui.filter()
        ));
        for row in &self.rows {
            let index = row.widget.index() as usize;
            if self.native && row.item.id.starts_with("wps-office") {
                row.toggle.set_sensitive(false);
            }
            row.toggle.connect_active_notify(glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |switch| {
                    let row = &ui.rows[index];
                    ui.list.select_row(Some(&row.widget));
                    ui.edit(row, |rule| rule.enabled = switch.is_active());
                    ui.update_count();
                    if ui.native && switch.is_active() && row.item.shortcut.is_none() {
                        let result =
                            std::process::Command::new(glib::home_dir().join(".local/bin/dam"))
                                .args(["hub", "blur", "sync"])
                                .output();
                        if !result.is_ok_and(|r| r.status.success()) {
                            ui.status.set_text(
                                "规则已保存，启动入口同步失败。请在 DAM 中检查独立磨砂。",
                            );
                        }
                    }
                }
            ));
        }
        for &(mode, ref card) in &self.cards {
            card.connect_clicked(glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |_| {
                    if let Some(row) = ui.current() {
                        ui.edit(row, |rule| rule.choose(mode));
                        ui.refresh(&ui.rule(row));
                    }
                }
            ));
        }
        for slider in [&self.strength, &self.opacity] {
            slider.scale.connect_value_changed(glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |_| {
                    if !ui.loading.get()
                        && let Some(row) = ui.current()
                    {
                        let s = ui.strength.scale.value().round() as u8;
                        let o = ui.opacity.scale.value().round() as u8;
                        ui.edit(row, |rule| rule.adjust(s, o));
                        ui.refresh(&ui.rule(row));
                    }
                }
            ));
        }
        self.alias.connect_changed(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |entry| {
                if !ui.loading.get()
                    && let Some(row) = ui.current()
                    && row.item.shortcut.is_none()
                {
                    ui.edit(row, |rule| {
                        rule.aliases = entry
                            .text()
                            .split([',', '，'])
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect()
                    });
                }
            }
        ));
    }

    fn current(&self) -> Option<&Row> {
        self.list
            .selected_row()
            .and_then(|row| self.rows.get(row.index() as usize))
    }

    fn rule(&self, row: &Row) -> Rule {
        self.rules
            .borrow()
            .get(&row.item.id)
            .unwrap_or(&row.item.default)
            .clone()
    }

    fn edit(&self, row: &Row, update: impl FnOnce(&mut Rule)) {
        let mut rules = self.rules.borrow_mut();
        let rule = rules
            .entry(row.item.id.clone())
            .or_insert_with(|| row.item.default.clone());
        update(rule);
        let enabled = rule.enabled;
        match rules::save(&self.path, &rules) {
            Ok(()) => self.status.set_text(if enabled {
                "已保存 · 已开启"
            } else {
                "已保存 · 开启左侧开关后应用"
            }),
            Err(e) => self.status.set_text(&format!("保存失败  {e}")),
        }
    }

    fn matches(&self, row: &Row) -> bool {
        let text = self.search.text();
        let query = glib::casefold(text.trim());
        let rules = self.rules.borrow();
        row.item
            .matches(&query, rules.get(&row.item.id).unwrap_or(&row.item.default))
    }

    fn update_count(&self) {
        let visible = self.rows.iter().filter(|r| self.matches(r)).count();
        let enabled = self.rows.iter().filter(|r| r.toggle.is_active()).count();
        self.count
            .set_text(&format!("{visible} 项   ·   已开启 {enabled} 个"));
    }

    fn filter(&self) {
        self.list.invalidate_filter();
        if !self.current().is_some_and(|row| self.matches(row)) {
            let first = self
                .rows
                .iter()
                .find(|row| self.matches(row))
                .map(|row| &row.widget);
            self.list.select_row(first);
        }
        self.update_count();
        self.detail.set_visible(self.current().is_some());
    }

    fn select(&self) {
        let Some(row) = self.current() else { return };
        let item = &row.item;
        let rule = self.rule(row);
        self.title.set_text(&item.title);
        self.detail
            .set_sensitive(!(self.native && item.id.starts_with("wps-office")));
        let ordinary = item.shortcut.is_none();
        self.aliases.set_visible(ordinary);
        self.show_buttons(row);
        self.strength
            .scale
            .parent()
            .unwrap()
            .set_visible(ordinary && !self.native);
        self.cards[0]
            .1
            .parent()
            .unwrap()
            .set_visible(ordinary && !self.native);
        self.notice
            .set_visible(ordinary && !self.loaded && !self.native);
        if let Some(shortcut) = item.shortcut {
            self.identity.set_text(&format!(
                "{}  ·  {shortcut}",
                item.id.trim_start_matches("layer:")
            ));
            self.tip.set_text("只调整浮层底板，文字、图标与窗口预览保持清晰。关闭开关后使用不透明底板。下次打开浮层时应用设置。");
        } else {
            self.identity.set_text(&item.id);
            if self.native {
                self.tip.set_text(if item.id.starts_with("wps-office") {
                    "WPS 使用 XWayland，无法应用独立磨砂。已有参数保留。"
                } else {
                    "不透明度只影响主窗口。交互式菜单可使用背景磨砂。跳过可识别的子窗口、对话框、登录窗和闪屏。仅支持原生 Wayland，首次开启后请完全退出应用再启动。"
                });
            } else {
                self.tip.set_text("预览为示意图。降低不透明度会让整个窗口变淡，包括文字和图标。应用已有透明背景时可设为 100%。");
            }
            self.notice
                .set_text("当前未检测到模糊版合成器。可以先保存设置，安装并重新登录后生效。");
        }
        self.loading.set(true);
        self.alias.set_text(&rule.aliases.join(", "));
        self.loading.set(false);
        self.refresh(&rule);
        self.status
            .set_text(if self.native && item.id.starts_with("wps-office") {
                "仅保留设置"
            } else if rule.enabled {
                "已开启"
            } else {
                "未开启，可先调整参数再打开左侧开关。"
            });
    }

    fn refresh(&self, rule: &Rule) {
        self.loading.set(true);
        self.strength.scale.set_value(rule.strength as f64);
        self.opacity.scale.set_value(rule.opacity as f64);
        self.strength.value.set_text(&rule.strength.to_string());
        self.opacity.value.set_text(&format!("{}%", rule.opacity));
        self.sample
            .set_paintable(Some(&preview::texture(rule.strength, rule.opacity)));
        for (mode, button) in &self.cards {
            button.set_active(*mode == rule.mode())
        }
        self.loading.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gio;

    #[test]
    #[ignore = "Run through tests/settings.sh in an isolated Xvfb session"]
    fn controls_and_persistence() {
        gtk::init().unwrap();
        let app = gtk::Application::new(None::<&str>, gio::ApplicationFlags::NON_UNIQUE);
        app.register(None::<&gio::Cancellable>).unwrap();
        let win = gtk::ApplicationWindow::builder().application(&app).build();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rules.json");
        let ui = Settings::attach(&win, path.clone(), Rules::new());
        win.present();
        assert_eq!(ui.rows[0].item.id, "layer:cosmic-search-light");
        assert_eq!(ui.rows[1].item.id, "layer:cosmic-switcher");
        assert_eq!(ui.opacity.scale.value(), 64.);
        assert!(ui.rows[0].toggle.is_active());
        assert!(!ui.aliases.is_visible());
        assert!(!path.exists());
        ui.strength.scale.set_value(13.);
        ui.opacity.scale.set_value(68.);
        let search = |q: &str| {
            ui.search.set_text(q);
            ui.filter();
        };
        search("切换器");
        assert_eq!(ui.opacity.scale.value(), 88.);
        ui.cards[1].1.emit_clicked();
        assert_eq!(ui.strength.scale.value(), 4.);
        ui.cards[2].1.emit_clicked();
        assert_eq!(ui.opacity.scale.value(), 88.);
        ui.strength.scale.set_value(2.);
        ui.opacity.scale.set_value(92.);
        ui.rows[1].toggle.set_active(false);
        search("alt+space");
        assert_eq!(ui.strength.scale.value(), 13.);
        search("no-match-123456789");
        assert!(!ui.detail.is_visible());
        search("");
        assert!(ui.detail.is_visible());
        assert_eq!(ui.rows[2].item.id, "layer:cosmic-app-grid");
        let first = &ui.rows[3];
        let second = &ui.rows[4];
        ui.list.select_row(Some(&first.widget));
        first.toggle.set_active(true);
        assert!(ui.aliases.is_visible());
        ui.strength.scale.set_value(13.);
        ui.opacity.scale.set_value(71.);
        ui.alias.set_text("Foo， Bar");
        ui.cards[1].1.emit_clicked();
        assert_eq!(ui.strength.scale.value(), 4.);
        ui.cards[2].1.emit_clicked();
        assert_eq!(ui.strength.scale.value(), 13.);
        ui.list.select_row(Some(&second.widget));
        assert!(!second.toggle.is_active());
        assert_eq!(ui.opacity.scale.value(), 82.);
        let rules = rules::read(&path).unwrap();
        let one = &rules[&first.item.id];
        assert_eq!(one.aliases, ["Foo", "Bar"]);
        assert_eq!(one.opacity, 71);
        assert!(one.enabled);
        let light = &rules["layer:cosmic-search-light"];
        let switch = &rules["layer:cosmic-switcher"];
        assert_eq!(
            (light.strength, light.opacity, light.enabled),
            (13, 68, true)
        );
        assert_eq!(
            (switch.strength, switch.opacity, switch.enabled),
            (2, 92, false)
        );
        first.toggle.set_active(false);
        assert!(!rules::read(&path).unwrap()[&first.item.id].enabled);
        // The isolated test session has no installed DAM. Mark a native
        // installation without launching any real command.
        let marker = glib::home_dir().join(".local/bin/cosmic-native-blur");
        assert!(
            glib::home_dir()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ui-session-")
        );
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        std::fs::write(&marker, []).unwrap();
        let ui = Settings::attach(&win, path.clone(), rules::read(&path).unwrap());
        ui.list.select_row(Some(&ui.rows[3].widget));
        assert!(ui.native);
        assert!(!ui.strength.scale.parent().unwrap().is_visible());
        assert!(ui.opacity.scale.is_visible());
        for row in &ui.rows {
            if row.item.id.starts_with("wps-office") {
                assert!(!row.toggle.is_sensitive());
            }
        }
        controls::exercise(&ui, &win);
        std::fs::remove_file(marker).unwrap();
        win.destroy();
    }
}
