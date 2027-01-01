// SPDX-License-Identifier: GPL-3.0-only
//! A user layer, with no file associations or file-manager D-Bus ownership.
mod actions;
use actions::*;
use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};
#[derive(Deserialize, Serialize, Clone)]
#[serde(default, deny_unknown_fields)]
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
fn tile(file: gio::File, name: &str, img: gtk::Image, size: i32, local: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("desktop-item");
    item_actions(&button, &file, local);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    img.set_pixel_size(size);
    content.append(&img);
    let title = gtk::Label::new(Some(name));
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.set_max_width_chars(12);
    content.append(&title);
    if name.chars().count() > 12 {
        button.set_tooltip_text(Some(name));
    }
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
                        edit_name(&button, None, Edit::Rename(path))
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
fn layout(grid: &gtk::Grid, height: i32, order: Order) {
    while let Some(c) = grid.first_child() {
        grid.remove(&c);
    }
    let opt = match fs::read(options()) {
        Ok(b) => match ron::de::from_bytes::<Options>(&b) {
            Ok(opt) => opt,
            Err(_) => return,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Options::default(),
        Err(_) => return,
    };
    let size = 48 * opt.icon_size.clamp(50, 500) / 100;
    let gap = 14 * opt.grid_spacing.clamp(50, 500) / 100;
    let mut icons = Vec::new();
    if opt.show_content {
        let mut entries = items(&folder());
        order.apply(&mut entries);
        for path in entries {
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

#[derive(Clone, Copy, PartialEq, Default)]
enum Order {
    #[default]
    Name,
    Modified,
    Size,
}
impl Order {
    fn apply(self, entries: &mut [PathBuf]) {
        use std::cmp::Reverse;
        match self {
            Self::Name => (),
            Self::Modified => entries
                .sort_by_cached_key(|p| Reverse(p.metadata().and_then(|m| m.modified()).ok())),
            Self::Size => {
                entries.sort_by_cached_key(|p| Reverse(p.metadata().ok().map(|m| m.len())))
            }
        }
    }
}
struct Surface {
    output: gdk::Monitor,
    win: gtk::ApplicationWindow,
    grid: gtk::Grid,
}
impl Surface {
    fn create(
        app: &gtk::Application,
        output: gdk::Monitor,
        order: Rc<std::cell::Cell<Order>>,
        signal: Rc<dyn Fn()>,
    ) -> Self {
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();
        win.add_css_class("desktop-layer");
        win.init_layer_shell();
        win.set_monitor(Some(&output));
        win.set_layer(Layer::Bottom);
        win.set_namespace(Some("dam-desktop-icons"));
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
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
        let canvas = gtk::ScrolledWindow::builder()
            .child(&grid)
            .focusable(true)
            .build();
        win.set_child(Some(&canvas));
        background_actions(&canvas, order.clone(), signal.clone());
        win.connect_realize(move |win| {
            if let Some(surface) = win.surface() {
                let signal = signal.clone();
                let last = std::cell::Cell::new((0, 0));
                surface.connect_layout(move |_, w, h| {
                    if last.replace((w, h)) != (w, h) {
                        signal()
                    }
                });
            }
        });
        layout(&grid, output.geometry().height(), order.get());
        win.present();
        // The layer surface exists only after GTK has mapped this window.
        unsafe extern "C" {
            fn desktop_overlap(window: *mut gtk::ffi::GtkWindow);
        }
        unsafe { desktop_overlap(win.as_ptr().cast()) };
        Self { output, win, grid }
    }
}
fn watch(app: &gtk::Application) {
    let css = gtk::CssProvider::new();
    // A fully empty GTK render tree produces no Wayland buffer. One pixel at
    // alpha 1/255 keeps the initial right-click target mapped with icons off.
    css.load_from_string("window.desktop-layer {background:linear-gradient(rgba(0,0,0,0.004),rgba(0,0,0,0.004)) no-repeat; background-size: 1px 1px;box-shadow:none;} button.desktop-item {background:transparent;box-shadow:none;border:none;padding:6px;border-radius:12px;} button.desktop-item:hover,button.desktop-item:focus{background:rgba(32,58,85,.58);} button.desktop-item > box > label {color:white;text-shadow:0 1px 3px black;font-size:13px;} .desktop-menu button {padding:6px 10px;border-radius:7px;} .desktop-menu label {font-size:14px;}");
    let display = gdk::Display::default().unwrap();
    gtk::style_context_add_provider_for_display(
        &display,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let screens = Rc::new(RefCell::new(Vec::<Surface>::new()));
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    let order = Rc::new(std::cell::Cell::new(Order::Name));
    let signal: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        screens,
        #[strong]
        order,
        move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove()
            }
            *pending.borrow_mut() = Some(glib::timeout_add_local_once(
                Duration::from_millis(130),
                glib::clone!(
                    #[strong]
                    pending,
                    #[weak]
                    screens,
                    #[strong]
                    order,
                    move || {
                        pending.borrow_mut().take();
                        for screen in screens.borrow().iter() {
                            layout(&screen.grid, screen.win.height().max(1), order.get());
                        }
                    }
                ),
            ));
        }
    ));
    let outputs = display.monitors();
    let sync = glib::clone!(
        #[weak]
        app,
        #[strong]
        screens,
        #[strong]
        signal,
        move |model: &gio::ListModel| {
            let current: Vec<_> = (0..model.n_items())
                .filter_map(|i| model.item(i)?.downcast::<gdk::Monitor>().ok())
                .collect();
            let mut live = screens.borrow_mut();
            live.retain(|s| {
                if current.contains(&s.output) {
                    true
                } else {
                    s.win.destroy();
                    false
                }
            });
            for monitor in current {
                if !live.iter().any(|s| s.output == monitor) {
                    live.push(Surface::create(
                        &app,
                        monitor,
                        order.clone(),
                        signal.clone(),
                    ));
                }
            }
        }
    );
    sync(&outputs);
    let handler = outputs.connect_items_changed(move |model, _, _, _| sync(model));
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
    volumes.connect_mount_removed(move |_, _| signal());
    let guard = app.hold();
    let handler = RefCell::new(Some(handler));
    app.connect_shutdown(move |_| {
        if let Some(id) = handler.take() {
            outputs.disconnect(id)
        }
        let _ = (&guard, &screens, &monitors, &volumes);
    });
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
