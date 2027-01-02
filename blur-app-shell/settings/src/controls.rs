// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use crate::buttons::{self, Calibration};
use std::process::Command;

pub(super) struct Controls {
    group: gtk::Box,
    toggle: gtk::Switch,
    hint: gtk::Label,
    prompts: gtk::CheckButton,
    busy: Cell<bool>,
}
impl Controls {
    pub(super) fn new(parent: &gtk::Box) -> Self {
        let group = container(Vertical, 6, 0);
        let line = container(Horizontal, 8, 0);
        let title = label("替换主窗口三键", "heading");
        title.set_hexpand(true);
        let toggle = gtk::Switch::builder().valign(gtk::Align::Center).build();
        line.append(&title);
        line.append(&toggle);
        group.append(&line);
        let hint = label("", "dim-label");
        group.append(&hint);
        let prompts = gtk::CheckButton::with_label("开启前提示打开应用（所有应用）");
        group.append(&prompts);
        group.append(&gtk::Separator::new(Horizontal));
        parent.append(&group);
        Self {
            group,
            toggle,
            hint,
            prompts,
            busy: Cell::new(false),
        }
    }
}

fn parse_capture(bytes: &[u8], ids: &[String]) -> Option<Calibration> {
    let mut lines = bytes.splitn(3, |c| *c == b'\n');
    let app_id = std::str::from_utf8(lines.next()?).ok()?;
    if !ids.iter().any(|id| id == app_id) {
        return None;
    }
    let (w, h) = std::str::from_utf8(lines.next()?).ok()?.split_once(' ')?;
    let (w, h) = (w.parse::<usize>().ok()?, h.parse::<usize>().ok()?);
    let pixels = lines.next()?;
    if w.checked_mul(h)? != pixels.len() {
        return None;
    }
    Some(Calibration {
        app_id: app_id.to_owned(),
        layout: buttons::detect(pixels, w, false)?,
    })
}

fn probe(ids: Vec<String>) -> Result<Calibration, &'static str> {
    let output =
        Command::new(glib::home_dir().join(".local/lib/cosmic-quickshot/cosmic-quickshot"))
            .arg("--titlebar")
            .args(&ids)
            .output()
            .map_err(|_| "找不到 DAM 窗口捕获工具，请检查安装。")?;
    match output.status.code(){
        Some(3)=>Err("未找到可见的主窗口。请在当前工作区打开应用或恢复已最小化的窗口，再重试。"),
        Some(4)=>Err("找到多个窗口。请只保留一个可见的主窗口，再重试。"),
        Some(0)=>parse_capture(&output.stdout,&ids).ok_or("没有识别到唯一的最小化、最大化和关闭按钮。请打开正常大小的主窗口，把指针移出标题栏后重试。"),
        _=>Err("无法捕获此应用窗口。请检查 COSMIC 会话和窗口捕获权限，打开主窗口后重试。"),
    }
}

impl Settings {
    fn skip_path(&self) -> PathBuf {
        self.path.with_file_name("skip-button-intro")
    }
    fn set_intro(&self, show: bool) {
        let path = self.skip_path();
        let result = if show {
            if path.exists() {
                fs::remove_file(&path)
            } else {
                Ok(())
            }
        } else {
            fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| fs::File::create_new(&path).map(drop))
        };
        self.loading.set(true);
        self.controls.prompts.set_active(!path.exists());
        self.loading.set(false);
        if result.is_err() {
            self.status.set_text("提示偏好未能保存。")
        }
    }
    pub(super) fn show_buttons(&self, row: &Row) {
        let c = &self.controls;
        c.group.set_visible(
            self.native && row.item.shortcut.is_none() && !row.item.id.starts_with("wps-office"),
        );
        let rule = self.rule(row);
        self.loading.set(true);
        c.toggle.set_active(rule.buttons.is_some());
        c.prompts.set_active(!self.skip_path().exists());
        self.loading.set(false);
        c.hint.set_text(if rule.buttons.is_some(){
            "已保存。首次接入请完全退出应用，再从应用列表启动。无法安全替换时保留原按钮。"
        }else{"开启时仅检测此应用的主窗口，不保存截图。保留 GPU 加速，仅支持兼容的 Wayland 共享内存窗口。"});
    }
    pub(super) fn connect_buttons(self: &Rc<Self>) {
        self.controls.prompts.connect_toggled(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |v| {
                if !ui.loading.get() {
                    ui.set_intro(v.is_active())
                }
            }
        ));
        self.controls.toggle.connect_state_set(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            #[upgrade_or]
            glib::Propagation::Stop,
            move |_, on| {
                if ui.loading.get() {
                    return glib::Propagation::Proceed;
                }
                if let Some(row) = ui.current() {
                    ui.show_buttons(row);
                    if !ui.controls.busy.get() {
                        if !on {
                            ui.commit_buttons(row, None)
                        } else if ui.skip_path().exists() {
                            ui.calibrate(row)
                        } else {
                            ui.prompt(row, None)
                        }
                    }
                }
                glib::Propagation::Stop
            }
        ));
    }
    fn prompt(self: &Rc<Self>, row: &Row, err: Option<&str>) {
        let Some(parent) = self.detail.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let dialog = gtk::Window::builder()
            .modal(true)
            .transient_for(&parent)
            .destroy_with_parent(true)
            .title(format!("{} · 窗口按钮", row.item.title))
            .default_width(420)
            .build();
        let body = container(Vertical, 14, 20);
        body.append(&label(err.unwrap_or("请先在当前工作区打开应用主窗口，保持正常大小。点击确定后，DAM 会在内存中识别右上角三个按钮。首次接入需要重启该应用。"),""));
        let skip = gtk::CheckButton::with_label("不再提示（仍会提示未找到窗口）");
        if err.is_none() {
            body.append(&skip)
        }
        let actions = container(Horizontal, 8, 0);
        actions.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label("取消");
        let accept = gtk::Button::with_label(if err.is_some() { "重试" } else { "确定" });
        accept.add_css_class("suggested-action");
        actions.append(&cancel);
        actions.append(&accept);
        body.append(&actions);
        dialog.set_child(Some(&body));
        dialog.set_default_widget(Some(&accept));
        let index = row.widget.index() as usize;
        cancel.connect_clicked(glib::clone!(
            #[weak]
            dialog,
            move |_| dialog.close()
        ));
        accept.connect_clicked(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            #[weak]
            dialog,
            move |_| {
                dialog.close();
                if skip.is_active() {
                    ui.set_intro(false)
                }
                ui.calibrate(&ui.rows[index]);
            }
        ));
        dialog.present();
    }
    fn calibrate(self: &Rc<Self>, row: &Row) {
        if self.controls.busy.replace(true) {
            return;
        }
        let mut ids = vec![row.item.id.clone()];
        ids.extend(
            self.rule(row)
                .aliases
                .into_iter()
                .filter(|s| !s.trim().is_empty() && !s.contains(['\n', '\r'])),
        );
        let index = row.widget.index() as usize;
        self.list.set_sensitive(false);
        self.search.set_sensitive(false);
        self.detail.set_sensitive(false);
        self.controls.hint.set_text("正在识别主窗口右上角的按钮…");
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(move || probe(ids))
                .await
                .unwrap_or(Err("窗口识别失败。"));
            let Some(ui) = weak.upgrade() else { return };
            ui.controls.busy.set(false);
            ui.list.set_sensitive(true);
            ui.search.set_sensitive(true);
            ui.detail.set_sensitive(true);
            let row = &ui.rows[index];
            ui.show_buttons(row);
            match result {
                Ok(cal) => ui.commit_buttons(row, Some(cal)),
                Err(e) => ui.prompt(row, Some(e)),
            }
        });
    }
    fn commit_buttons(&self, row: &Row, cal: Option<Calibration>) {
        let enable = cal.is_some();
        let id = &row.item.id;
        let result = (|| -> std::io::Result<()> {
            let before = rules::read(&self.path)?;
            let mut next = before.clone();
            next.entry(id.clone())
                .or_insert_with(|| row.item.default.clone())
                .buttons = cal;
            rules::save(&self.path, &next)?;
            if enable
                && !Command::new(glib::home_dir().join(".local/bin/dam"))
                    .args(["hub", "blur", "sync", id])
                    .output()
                    .is_ok_and(|r| r.status.success())
            {
                if rules::read(&self.path)? == next {
                    rules::save(&self.path, &before)?
                }
                return Err(std::io::Error::other(
                    "该应用的启动入口不支持 Wayland 转发或同步失败",
                ));
            }
            *self.rules.borrow_mut() = next;
            Ok(())
        })();
        self.show_buttons(row);
        match result {
            Err(e) => self.status.set_text(&format!("设置失败  {e}")),
            Ok(()) => self.status.set_text(if enable {
                "三键识别成功，规则已保存。"
            } else {
                "已关闭按钮替换，磨砂设置不变。"
            }),
        }
    }
}

#[test]
fn invalid_capture() {
    assert!(parse_capture(b"other\n100 40\n", &["App".into()]).is_none());
    assert!(parse_capture(b"App\n100 40\n", &["App".into()]).is_none());
}

#[cfg(test)]
pub(super) fn exercise(ui: &Rc<Settings>, win: &gtk::ApplicationWindow) {
    use std::os::unix::fs::PermissionsExt;
    let row = ui
        .rows
        .iter()
        .find(|r| r.item.shortcut.is_none() && !r.item.id.starts_with("wps-office"))
        .unwrap();
    ui.list.select_row(Some(&row.widget));
    let toggle = &ui.controls.toggle;
    let active = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.is_visible() && w.transient_for().as_ref() == Some(win.upcast_ref()))
    };
    let wait = || {
        let context = glib::MainContext::default();
        let start = std::time::Instant::now();
        while ui.controls.busy.get() {
            assert!(start.elapsed().as_secs() < 8);
            context.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    let script = |path: &str, text: &str| {
        let path = glib::home_dir().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    };
    let helper = ".local/lib/cosmic-quickshot/cosmic-quickshot";
    script(helper, "exit 3");
    assert!(!toggle.is_active());
    toggle.set_active(true);
    let prompt = active().expect("intro");
    assert!(!toggle.is_active());
    prompt.close();
    assert!(ui.rule(row).buttons.is_none());
    ui.controls.prompts.set_active(false);
    assert!(ui.skip_path().exists());
    toggle.set_active(true);
    wait();
    let retry = active().expect("still prompt if the window is missing");
    let button = retry
        .default_widget()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    assert_eq!(button.label().as_deref(), Some("重试"));
    script(
        helper,
        r#"printf '%s\n240 80\n' "$2"
python3 -c 'import sys
a=bytearray([240]*19200)
for x in range(18):
 for y in range(18):
  for i,yes in enumerate([y>15,min(x,y,17-x,17-y)<2,x==y or x+y==17]):
   if yes:a[(26+y)*240+71+i*64+x]=20
sys.stdout.buffer.write(a)'"#,
    );
    script(".local/bin/dam", "test \"$1 $2 $3\" = 'hub blur sync'");
    let before = ui.rule(row);
    button.emit_clicked();
    wait();
    assert!(toggle.is_active(), "{}", ui.status.text());
    assert!(
        rules::read(&ui.path).unwrap()[&row.item.id]
            .buttons
            .is_some()
    );
    toggle.set_active(false);
    assert_eq!(ui.rule(row), before);
    assert!(!toggle.is_active());
    ui.controls.prompts.set_active(true);
    assert!(!ui.skip_path().exists());
}
