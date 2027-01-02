// SPDX-License-Identifier: GPL-3.0-only
#[path = "../../buttons.rs"]
mod buttons;
mod catalog;
mod preview;
mod rules;
mod ui;

use gtk::{gio, glib, prelude::*};
use std::{
    io::{self, Write},
    process::ExitCode,
};

fn main() -> ExitCode {
    // The headless --list command also needs the session locale for GIO.
    // SAFETY: called once, before GTK, GIO and their worker threads start.
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if std::env::args().any(|arg| arg == "--list") {
        let mut out = io::stdout().lock();
        for app in catalog::applications() {
            if let Err(e) = writeln!(out, "{}\t{}", app.id, app.title) {
                return if e.kind() == io::ErrorKind::BrokenPipe {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                };
            }
        }
        return ExitCode::SUCCESS;
    }
    let app = gtk::Application::new(
        Some("io.github.BlurAppShell"),
        gio::ApplicationFlags::empty(),
    );
    app.connect_activate(|app| {
        if let Some(win) = app.active_window() {
            win.present();
            return;
        }
        let path = glib::user_config_dir().join("blur-app-shell/rules.json");
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .title("应用磨砂与窗口按钮")
            .default_width(980)
            .default_height(680)
            .build();
        match rules::read(&path) {
            Ok(rules) => {
                ui::Settings::attach(&win, path, rules);
            }
            Err(e) => {
                win.set_title(Some("读取配置失败"));
                let msg = gtk::Label::builder()
                    .label(format!("请检查 {}\n{e}", path.display()))
                    .wrap(true)
                    .margin_start(24)
                    .margin_end(24)
                    .margin_top(24)
                    .margin_bottom(24)
                    .selectable(true)
                    .build();
                win.set_default_size(520, 160);
                win.set_child(Some(&msg));
            }
        }
        win.present();
    });
    app.run().into()
}
