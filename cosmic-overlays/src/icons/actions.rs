// SPDX-License-Identifier: GPL-3.0-only
use super::*;
mod transfer;
use std::{cell::Cell, process::Command};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn message(title: &str, body: &str) {
    gtk::AlertDialog::builder()
        .message(title)
        .detail(body)
        .build()
        .show(gtk::Window::NONE);
}
fn run(mut cmd: Command) {
    match cmd.env_remove("WAYLAND_SOCKET").spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => message("无法启动应用", &e.to_string()),
    }
}
fn terminal(dir: &Path) {
    let mut cmd = Command::new("x-terminal-emulator");
    cmd.current_dir(dir);
    run(cmd)
}
#[allow(deprecated)]
fn choose(file: &gio::File) {
    let dlg = gtk::AppChooserDialog::new(gtk::Window::NONE, gtk::DialogFlags::MODAL, file);
    let target = file.clone();
    dlg.connect_response(move |dlg, resp| {
        if resp == gtk::ResponseType::Ok
            && let Some(app) = dlg.app_info()
            && let Err(e) = app.launch(std::slice::from_ref(&target), gio::AppLaunchContext::NONE)
        {
            message("无法打开", &e.to_string());
        }
        dlg.close();
    });
    dlg.present();
}
pub(super) fn open(file: &gio::File) {
    use std::os::unix::fs::PermissionsExt;
    if let Some(p) = file.path()
        && let Ok(info) = file.query_info(
            "standard::content-type",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        && let Some(mime) = info.content_type()
    {
        if p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        {
            match mime.as_str() {
                "application/x-desktop" => {
                    if let Some(app) = gio_unix::DesktopAppInfo::from_filename(&p) {
                        if let Err(e) = app.launch(&[], gio::AppLaunchContext::NONE) {
                            message("无法启动应用", &e.to_string())
                        }
                        return;
                    }
                }
                "application/x-executable" | "application/vnd.appimage" => {
                    return run(Command::new(p));
                }
                _ => (),
            }
        }
        if let Some(app) = gio::AppInfo::default_for_type(&mime, false)
            && app
                .launch(std::slice::from_ref(file), gio::AppLaunchContext::NONE)
                .is_ok()
        {
            return;
        }
        return choose(file);
    }
    let target = file.clone();
    gio::AppInfo::launch_default_for_uri_async(
        &file.uri(),
        gio::AppLaunchContext::NONE,
        gio::Cancellable::NONE,
        move |r| {
            if r.is_err() {
                choose(&target)
            }
        },
    );
}
type Point = Option<(f64, f64)>;
fn popup(anchor: &impl IsA<gtk::Widget>, point: Point) -> gtk::Popover {
    let pop = gtk::Popover::builder()
        .has_arrow(false)
        .autohide(true)
        .build();
    pop.set_parent(anchor);
    if let Some((x, y)) = point {
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    pop.connect_closed(|p| p.unparent());
    pop
}
pub(super) enum Edit {
    Rename(PathBuf),
    NewDir,
    NewFile,
}
pub(super) fn edit_name(anchor: &impl IsA<gtk::Widget>, point: Point, task: Edit) {
    let panel = popup(anchor, point);
    let editor = gtk::Entry::builder().width_chars(24).build();
    let (name, end) = match &task {
        Edit::Rename(p) => {
            let n = p.file_name().unwrap().to_string_lossy().into_owned();
            let end = if p.is_dir() {
                n.chars().count()
            } else {
                p.file_stem().unwrap().to_string_lossy().chars().count()
            };
            (n, end)
        }
        Edit::NewDir => ("新建文件夹".into(), 5),
        Edit::NewFile => ("新建文件.txt".into(), 4),
    };
    editor.set_text(&name);
    panel.set_child(Some(&editor));
    editor.connect_activate(glib::clone!(
        #[weak]
        panel,
        move |entry| {
            let name = entry.text();
            let save = || -> Result<()> {
                if name.is_empty() || name.contains('/') || matches!(name.as_str(), "." | "..") {
                    return Err("无效的名称".into());
                }
                let to = folder().join(name.as_str());
                match &task {
                    Edit::Rename(path) => {
                        gio::File::for_path(path)
                            .set_display_name(&name, gio::Cancellable::NONE)?;
                    }
                    Edit::NewDir => fs::create_dir(to)?,
                    Edit::NewFile => {
                        fs::File::create_new(to)?;
                    }
                }
                Ok(())
            };
            match save() {
                Ok(()) => panel.popdown(),
                Err(e) => {
                    entry.add_css_class("error");
                    entry.set_tooltip_text(Some(&e.to_string()));
                }
            }
        }
    ));
    panel.popup();
    editor.grab_focus();
    editor.select_region(0, end as i32);
}
struct Menu {
    pop: gtk::Popover,
    list: gtk::Box,
}
impl Menu {
    fn new(anchor: &impl IsA<gtk::Widget>, point: Point) -> Self {
        let pop = popup(anchor, point);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 1);
        list.add_css_class("desktop-menu");
        list.set_width_request(196);
        pop.set_child(Some(&list));
        Self { pop, list }
    }
    fn row(&self, name: &str, action: impl Fn() + 'static) {
        let item = gtk::Button::new();
        item.add_css_class("flat");
        item.set_child(Some(&gtk::Label::builder().label(name).xalign(0.).build()));
        let pop = self.pop.downgrade();
        item.connect_clicked(move |_| {
            if let Some(p) = pop.upgrade() {
                p.popdown()
            }
            action()
        });
        self.list.append(&item);
    }
    fn divider(&self) {
        self.list
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal))
    }
}
fn add_widgets(anchor: &gtk::ScrolledWindow, point: Point) {
    let menu = Menu::new(anchor, point);
    for (label, kind) in [
        ("天气", "weather"),
        ("日历", "calendar"),
        ("CPU 和内存", "monitor"),
        ("设备状态", "status"),
        ("灵动岛", "island"),
    ] {
        menu.row(label, move || {
            let mut cmd = Command::new(glib::home_dir().join(".local/bin/cosmic-desktop-widgets"));
            cmd.args(["--add", kind]);
            run(cmd)
        })
    }
    menu.pop.popup();
}
fn store(path: &Path, original: Option<&[u8]>, opt: &Options) -> Result<()> {
    if path.is_symlink() {
        return Err("保留链接配置".into());
    }
    let file = gio::File::for_path(path);
    let bytes = ron::ser::to_string_pretty(opt, ron::ser::PrettyConfig::default())?;
    if let Some(old) = original {
        let (data, etag) = file.load_contents(gio::Cancellable::NONE)?;
        if &data[..] != old {
            return Err("设置已变化，请重新打开".into());
        }
        // Refuse to drop unknown fields or invalid settings on future releases.
        let _: Options = ron::de::from_bytes(old)?;
        file.replace_contents(
            bytes.as_bytes(),
            etag.as_deref(),
            false,
            gio::FileCreateFlags::NONE,
            gio::Cancellable::NONE,
        )?;
    } else {
        use std::io::Write;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::File::create_new(path)?.write_all(bytes.as_bytes())?;
    }
    Ok(())
}
fn settings(anchor: &gtk::ScrolledWindow, point: Point) {
    let menu = Menu::new(anchor, point);
    let path = options();
    let original = fs::read(&path).ok();
    let Ok(opt) = original
        .as_deref()
        .map(ron::de::from_bytes::<Options>)
        .transpose()
    else {
        return message("保留现有设置", "无法读取桌面配置，未写入任何内容");
    };
    let opt = opt.unwrap_or_default();
    let toggle = |label, value| {
        let ctl = gtk::CheckButton::with_label(label);
        ctl.set_active(value);
        menu.list.append(&ctl);
        ctl
    };
    let files = toggle("桌面文件夹内容", opt.show_content);
    let drives = toggle("已挂载的驱动器", opt.show_mounted_drives);
    let trash = toggle("回收站", opt.show_trash);
    menu.divider();
    let scale = |label, value: i32| {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(
            &gtk::Label::builder()
                .label(label)
                .hexpand(true)
                .xalign(0.)
                .build(),
        );
        let ctl = gtk::SpinButton::with_range(50., 500., 25.);
        ctl.set_value(value.into());
        row.append(&ctl);
        menu.list.append(&row);
        ctl
    };
    let size = scale("图标大小 (%)", opt.icon_size);
    let gap = scale("图标间距 (%)", opt.grid_spacing);
    menu.row("应用", move || {
        let opt = Options {
            show_content: files.is_active(),
            show_mounted_drives: drives.is_active(),
            show_trash: trash.is_active(),
            icon_size: size.value_as_int(),
            grid_spacing: gap.value_as_int(),
        };
        if let Err(e) = store(&path, original.as_deref(), &opt) {
            message("未保存桌面设置", &e.to_string())
        }
    });
    menu.pop.popup();
}
fn right_click(anchor: &impl IsA<gtk::Widget>, action: impl Fn(Point) + 'static) {
    let click = gtk::GestureClick::new();
    click.set_button(3);
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        action(Some((x, y)))
    });
    anchor.add_controller(click);
}
pub(super) fn background_actions(
    canvas: &gtk::ScrolledWindow,
    order: Rc<Cell<Order>>,
    signal: Rc<dyn Fn()>,
) {
    transfer::accept(canvas, folder());
    let left = gtk::GestureClick::new();
    left.set_button(1);
    left.connect_pressed(glib::clone!(
        #[weak]
        canvas,
        move |_, _, x, y| {
            if canvas.pick(x, y, gtk::PickFlags::DEFAULT).is_none_or(|w| {
                w.ancestor(gtk::Button::static_type()).is_none() && !w.is::<gtk::Button>()
            }) {
                canvas.grab_focus();
            }
        }
    ));
    canvas.add_controller(left);
    right_click(
        canvas,
        glib::clone!(
            #[weak]
            canvas,
            move |point| {
                let menu = Menu::new(&canvas, point);
                menu.row(
                    "新建文件夹",
                    glib::clone!(
                        #[weak]
                        canvas,
                        move || edit_name(&canvas, point, Edit::NewDir)
                    ),
                );
                menu.row(
                    "新建文件",
                    glib::clone!(
                        #[weak]
                        canvas,
                        move || edit_name(&canvas, point, Edit::NewFile)
                    ),
                );
                menu.row("在终端打开", || terminal(&folder()));
                menu.row(
                    "粘贴",
                    glib::clone!(
                        #[weak]
                        canvas,
                        move || transfer::paste(&canvas.clipboard(), folder())
                    ),
                );
                menu.divider();
                if glib::home_dir()
                    .join(".local/bin/cosmic-desktop-widgets")
                    .is_file()
                {
                    menu.row(
                        "添加桌面小组件  ›",
                        glib::clone!(
                            #[weak]
                            canvas,
                            move || add_widgets(&canvas, point)
                        ),
                    );
                }
                for (label, arg) in [
                    ("更改壁纸", "wallpaper"),
                    ("桌面外观", "desktop"),
                    ("显示设置", "displays"),
                ] {
                    menu.row(label, move || {
                        let mut cmd = Command::new("cosmic-settings");
                        cmd.arg(arg);
                        run(cmd)
                    })
                }
                menu.divider();
                for (name, mode) in [
                    ("按名称排序", Order::Name),
                    ("按修改日期排序", Order::Modified),
                    ("按大小排序", Order::Size),
                ] {
                    let label = if order.get() == mode {
                        format!("✓   {name}")
                    } else {
                        format!("      {name}")
                    };
                    menu.row(
                        &label,
                        glib::clone!(
                            #[strong]
                            order,
                            #[strong]
                            signal,
                            move || {
                                order.set(mode);
                                signal()
                            }
                        ),
                    )
                }
                menu.row(
                    "桌面视图选项…",
                    glib::clone!(
                        #[weak]
                        canvas,
                        move || settings(&canvas, point)
                    ),
                );
                menu.pop.popup();
            }
        ),
    );
}
pub(super) fn item_actions(tile: &gtk::Button, file: &gio::File, local: bool) {
    if local {
        transfer::offer(tile, file)
    }
    if let Some(dir) = file.path().filter(|p| p.is_dir()) {
        transfer::accept(tile, dir)
    }
    right_click(
        tile,
        glib::clone!(
            #[strong]
            file,
            #[weak]
            tile,
            move |point| {
                tile.grab_focus();
                let menu = Menu::new(&tile, point);
                menu.row(
                    "打开",
                    glib::clone!(
                        #[strong]
                        file,
                        move || open(&file)
                    ),
                );
                if let Some(path) = file.path() {
                    menu.row(
                        "打开方式…",
                        glib::clone!(
                            #[strong]
                            file,
                            move || choose(&file)
                        ),
                    );
                    if path.is_dir() {
                        menu.row(
                            "在终端打开",
                            glib::clone!(
                                #[strong]
                                path,
                                move || terminal(&path)
                            ),
                        );
                        menu.row(
                            "粘贴到文件夹",
                            glib::clone!(
                                #[strong]
                                path,
                                #[weak]
                                tile,
                                move || transfer::paste(&tile.clipboard(), path.clone())
                            ),
                        );
                    }
                    menu.divider();
                    if local {
                        menu.row(
                            "重命名",
                            glib::clone!(
                                #[strong]
                                path,
                                #[weak]
                                tile,
                                move || edit_name(&tile, None, Edit::Rename(path.clone()))
                            ),
                        );
                        menu.row(
                            "剪切",
                            glib::clone!(
                                #[strong]
                                file,
                                #[weak]
                                tile,
                                move || transfer::clip(&tile.clipboard(), &file, true)
                            ),
                        );
                    }
                    menu.row(
                        "复制",
                        glib::clone!(
                            #[strong]
                            file,
                            #[weak]
                            tile,
                            move || transfer::clip(&tile.clipboard(), &file, false)
                        ),
                    );
                    menu.row(
                        "复制路径",
                        glib::clone!(
                            #[strong]
                            path,
                            #[weak]
                            tile,
                            move || tile.clipboard().set_text(&path.to_string_lossy())
                        ),
                    );
                    menu.row(
                        "属性",
                        glib::clone!(
                            #[strong]
                            path,
                            move || {
                                let size = path
                                    .metadata()
                                    .ok()
                                    .filter(|m| m.is_file())
                                    .map(|m| format!("\n{} 字节", m.len()))
                                    .unwrap_or_default();
                                message("项目属性", &format!("{}{size}", path.display()))
                            }
                        ),
                    );
                    if local {
                        menu.divider();
                        menu.row(
                            "移至回收站",
                            glib::clone!(
                                #[strong]
                                file,
                                move || file.trash_async(
                                    glib::Priority::DEFAULT,
                                    gio::Cancellable::NONE,
                                    |r| if let Err(e) = r {
                                        message("未移到回收站", &e.to_string())
                                    }
                                )
                            ),
                        );
                    }
                }
                menu.pop.popup();
            }
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_save_recognised_unchanged_config() -> Result<()> {
        let root =
            std::env::temp_dir().join(format!("desktop-options-{}", glib::uuid_string_random()));
        fs::create_dir(&root)?;
        let path = root.join("desktop");
        let old = b"(show_content:false,icon_size:125,)";
        fs::write(&path, old)?;
        let mut opt: Options = ron::de::from_bytes(old)?;
        opt.show_trash = true;
        store(&path, Some(old), &opt)?;
        let read: Options = ron::de::from_bytes(&fs::read(&path)?)?;
        assert!(read.show_trash && !read.show_content && read.icon_size == 125);
        assert!(store(&path, Some(old), &opt).is_err());
        let newer = b"(show_content:false,another_setting:true,)";
        fs::write(&path, newer)?;
        assert!(store(&path, Some(newer), &opt).is_err());
        assert_eq!(&fs::read(&path)?[..], newer);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
