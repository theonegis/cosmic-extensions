// SPDX-License-Identifier: GPL-3.0-only
//! A user layer, with no file associations or file-manager D-Bus ownership.
use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::Deserialize;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};
#[derive(Deserialize)]
#[serde(default)]
struct Options {
    grid_spacing: i32,
    icon_size: i32,
    show_content: bool,
    show_trash: bool,
    show_mounted_drives: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            grid_spacing: 100,
            icon_size: 100,
            show_content: true,
            show_trash: false,
            show_mounted_drives: false,
        }
    }
}
fn options() -> PathBuf {
    glib::user_config_dir().join("cosmic/com.system76.CosmicFiles/v1/desktop")
}
fn folder() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Desktop)
        .unwrap_or_else(|| glib::home_dir().join("Desktop"))
}
fn items(path: &Path) -> Vec<PathBuf> {
    let hidden = fs::read_to_string(path.join(".hidden")).unwrap_or_default();
    let mut files = Vec::new();
    for entry in fs::read_dir(path).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if !s.starts_with('.') && !hidden.lines().any(|line| line == s) {
            files.push(entry.path())
        }
    }
    files.sort_by_cached_key(|p| (!p.is_dir(), p.to_string_lossy().to_lowercase()));
    files
}
fn open(file: &gio::File) {
    gio::AppInfo::launch_default_for_uri_async(
        &file.uri(),
        None::<&gio::AppLaunchContext>,
        None::<&gio::Cancellable>,
        |r| {
            if r.is_err() {
                eprintln!("无法使用默认应用打开桌面项目")
            }
        },
    );
}
fn rename(button: &gtk::Button, path: &Path) {
    let editor = gtk::Entry::builder().width_chars(22).build();
    editor.set_text(&path.file_name().unwrap().to_string_lossy());
    let panel = gtk::Popover::new();
    panel.set_parent(button);
    panel.set_child(Some(&editor));
    panel.connect_closed(|p| p.unparent());
    let old = gio::File::for_path(path);
    editor.connect_activate(glib::clone!(
        #[weak]
        panel,
        move |entry| {
            let name = entry.text();
            if !name.is_empty()
                && !name.contains('/')
                && !matches!(name.as_str(), "." | "..")
                && old.set_display_name(&name, gio::Cancellable::NONE).is_ok()
            {
                panel.popdown()
            } else {
                entry.add_css_class("error");
                entry.set_tooltip_text(Some("请检查文件名和同名项目"));
            }
        }
    ));
    panel.popup();
    editor.grab_focus();
    let end = path.file_stem().unwrap().to_string_lossy().chars().count() as i32;
    editor.select_region(0, end);
}
fn tile(file: gio::File, name: &str, img: gtk::Image, size: i32, local: bool) -> gtk::Button {
    let button = gtk::Button::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    img.set_pixel_size(size);
    content.append(&img);
    let title = gtk::Label::new(Some(name));
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.set_max_width_chars(12);
    content.append(&title);
    button.set_tooltip_text(Some(name));
    button.set_child(Some(&content));
    let clicks = gtk::GestureClick::new();
    clicks.set_button(1);
    clicks.set_propagation_phase(gtk::PropagationPhase::Capture);
    let target = file.clone();
    clicks.connect_pressed(glib::clone!(
        #[weak]
        button,
        move |s, n, _, _| {
            button.grab_focus();
            if n == 2 {
                s.set_state(gtk::EventSequenceState::Claimed);
                open(&target);
            }
        }
    ));
    button.add_controller(clicks);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        button,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            if button
                .last_child()
                .is_some_and(|child| child.is::<gtk::Popover>())
            {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter => open(&file),
                gdk::Key::space | gdk::Key::F2 if local => {
                    if let Some(path) = file.path() {
                        rename(&button, &path)
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    button.add_controller(keys);
    button
}
fn layout(grid: &gtk::Grid, height: i32) {
    while let Some(c) = grid.first_child() {
        grid.remove(&c);
    }
    let opt = fs::read_to_string(options())
        .ok()
        .and_then(|s| ron::from_str::<Options>(&s).ok())
        .unwrap_or_default();
    let size = 48 * opt.icon_size.clamp(50, 300) / 100;
    let gap = 14 * opt.grid_spacing.clamp(25, 300) / 100;
    let mut icons = Vec::new();
    if opt.show_content {
        for path in items(&folder()) {
            let file = gio::File::for_path(&path);
            let Ok(info) = file.query_info(
                "standard::display-name,standard::icon",
                gio::FileQueryInfoFlags::NONE,
                gio::Cancellable::NONE,
            ) else {
                continue;
            };
            let image = info
                .icon()
                .as_ref()
                .map(gtk::Image::from_gicon)
                .unwrap_or_else(|| gtk::Image::from_icon_name("text-x-generic"));
            icons.push(tile(file, &info.display_name(), image, size, true));
        }
    }
    if opt.show_mounted_drives {
        for mount in gio::VolumeMonitor::get()
            .mounts()
            .into_iter()
            .filter(|m| !m.is_shadowed())
        {
            icons.push(tile(
                mount.root(),
                &mount.name(),
                gtk::Image::from_gicon(&mount.icon()),
                size,
                false,
            ));
        }
    }
    if opt.show_trash {
        icons.push(tile(
            gio::File::for_uri("trash:///"),
            "回收站",
            gtk::Image::from_icon_name("user-trash"),
            size,
            false,
        ));
    }
    let slots = ((height - 32) / (size + 40 + gap)).max(1);
    let cols = (icons.len() as i32 - 1) / slots;
    grid.set_row_spacing(gap as u32);
    grid.set_column_spacing(gap as u32);
    for (i, button) in icons.into_iter().enumerate() {
        let n = i as i32;
        grid.attach(&button, cols - n / slots, n % slots, 1, 1);
    }
}
fn refresh(win: &gtk::ApplicationWindow, grid: &gtk::Grid) {
    layout(grid, win.height().max(480));
    win.set_visible(grid.first_child().is_some());
}
fn watch(app: &gtk::Application) {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .build();
    win.init_layer_shell();
    win.set_layer(Layer::Bottom);
    win.set_namespace(Some("dam-desktop-icons"));
    for edge in [Edge::Right, Edge::Top, Edge::Bottom] {
        win.set_anchor(edge, true);
    }
    win.set_keyboard_mode(KeyboardMode::OnDemand);
    let grid = gtk::Grid::builder()
        .valign(gtk::Align::Start)
        .halign(gtk::Align::End)
        .column_homogeneous(true)
        .margin_top(12)
        .margin_end(12)
        .build();
    win.set_child(Some(&grid));
    let css = gtk::CssProvider::new();
    css.load_from_string("window { background: transparent; box-shadow:none; } button {background:transparent; box-shadow:none; border:none; padding:6px; border-radius:12px;} button:hover,button:focus{background:rgba(32,58,85,.58);} button label{color:white; text-shadow:0 1px 3px black;font-size:13px;}");
    gtk::style_context_add_provider_for_display(
        &WidgetExt::display(&win),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    let signal = Rc::new(glib::clone!(
        #[weak]
        win,
        #[weak]
        grid,
        move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            *pending.borrow_mut() = Some(glib::timeout_add_local_once(
                Duration::from_millis(130),
                glib::clone!(
                    #[strong]
                    pending,
                    #[weak]
                    win,
                    #[weak]
                    grid,
                    move || {
                        pending.borrow_mut().take();
                        refresh(&win, &grid);
                    }
                ),
            ));
        }
    ));
    let mut monitors = vec![];
    for dir in [folder(), options().parent().unwrap().to_owned()] {
        if let Ok(m) = gio::File::for_path(dir)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        {
            let event = signal.clone();
            m.connect_changed(move |_, _, _, _| event());
            monitors.push(m);
        }
    }
    let volumes = gio::VolumeMonitor::get();
    let event = signal.clone();
    volumes.connect_mount_added(move |_, _| event());
    let event = signal.clone();
    volumes.connect_mount_removed(move |_, _| event());
    win.connect_notify_local(Some("height"), move |_, _| signal());
    let guard = app.hold();
    app.connect_shutdown(move |_| {
        let _ = (&guard, &monitors, &volumes);
    });
    refresh(&win, &grid);
}
pub fn run() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("local.cosmic.DesktopIcons")
        .build();
    app.connect_startup(|app| {
        if gtk4_layer_shell::is_supported() {
            watch(app)
        } else {
            app.quit()
        }
    });
    app.connect_activate(|_| {});
    app.run_with_args(&["dam-desktop-icons"])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_matches_hidden() {
        let root = std::env::temp_dir().join(format!("dam-icon-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join(".hidden"), "秘密.txt\n").unwrap();
        for name in ["visible.txt", "秘密.txt", ".secret"] {
            fs::write(root.join(name), "").unwrap()
        }
        assert_eq!(items(&root), [root.join("visible.txt")]);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn preserve_off() {
        let config: Options = ron::from_str("(show_content:false,)").unwrap();
        assert!(!config.show_content);
    }
}
