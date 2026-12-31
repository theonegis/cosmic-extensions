// SPDX-License-Identifier: GPL-3.0-only
use gtk::{glib, prelude::*};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const PANELS: [(&str, &str, u64); 3] = [
    ("layer:cosmic-app-grid", "应用程序", 64),
    ("layer:cosmic-search-light", "Search Light", 64),
    ("layer:cosmic-switcher", "窗口与应用切换器", 88),
];

fn read(path: &Path) -> io::Result<Value> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!({})),
        Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => (),
        _ => return Err(io::Error::other("配置文件不可用")),
    }
    let v: Value = serde_json::from_slice(&fs::read(path)?)?;
    if !v.is_object() {
        return Err(io::Error::other("规则格式错误"));
    }
    Ok(v)
}

fn save(path: &Path, rows: &[(&str, bool, u64)]) -> io::Result<()> {
    let mut v = read(path)?;
    for &(key, on, alpha) in rows {
        let rule = v
            .as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert_with(|| json!({}));
        if !rule.is_object() {
            return Err(io::Error::other("面板规则格式错误"));
        }
        rule["enabled"] = json!(on);
        rule["opacity"] = json!(alpha);
    }
    let bytes = serde_json::to_vec_pretty(&v)?;
    if bytes.len() > 1024 * 1024 {
        return Err(io::Error::other("规则文件过大"));
    }
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    tmp.write_all(&bytes)?;
    tmp.persist(path)?;
    Ok(())
}

fn window(app: &gtk::Application) -> gtk::ApplicationWindow {
    let path = glib::user_config_dir().join("blur-app-shell/rules.json");
    let rules = read(&path);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 16);
    body.set_margin_top(24);
    body.set_margin_bottom(24);
    body.set_margin_start(24);
    body.set_margin_end(24);
    let intro = gtk::Label::builder()
        .label("磨砂强度跟随 COSMIC 主题。下方调整面板不透明度，关闭磨砂后使用实色背景。")
        .wrap(true)
        .xalign(0.)
        .build();
    body.append(&intro);
    let mut rows = Vec::new();
    for (key, name, default) in PANELS {
        let rule = rules.as_ref().map(|v| &v[key]).unwrap_or(&Value::Null);
        let on = gtk::Switch::builder()
            .active(rule["enabled"].as_bool().unwrap_or(true))
            .valign(gtk::Align::Center)
            .build();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(
            &gtk::Label::builder()
                .label(name)
                .width_chars(18)
                .xalign(0.)
                .build(),
        );
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 20., 100., 1.);
        scale.set_value(
            rule["opacity"]
                .as_u64()
                .filter(|n| (20..=100).contains(n))
                .unwrap_or(default) as f64,
        );
        scale.set_hexpand(true);
        scale.set_draw_value(true);
        scale.set_digits(0);
        scale.set_value_pos(gtk::PositionType::Right);
        scale.set_format_value_func(|_, v| format!("{v:.0}%"));
        on.bind_property("active", &scale, "sensitive")
            .sync_create()
            .build();
        row.append(&scale);
        row.append(&on);
        body.append(&row);
        rows.push((key, on, scale));
    }
    let status = gtk::Label::builder()
        .wrap(true)
        .xalign(0.)
        .hexpand(true)
        .build();
    let button = gtk::Button::with_label("应用");
    button.add_css_class("suggested-action");
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    bar.append(&status);
    bar.append(&button);
    body.append(&bar);
    if let Err(e) = rules {
        status.set_label(&e.to_string());
        button.set_sensitive(false);
    }
    button.connect_clicked(move |_| {
        let data: Vec<_> = rows
            .iter()
            .map(|(key, on, scale)| (*key, on.is_active(), scale.value() as u64))
            .collect();
        match save(&path, &data) {
            Ok(()) => status.set_label("已保存，下次打开面板时生效。"),
            Err(e) => status.set_label(&format!("无法保存 · {e}")),
        }
    });
    gtk::ApplicationWindow::builder()
        .application(app)
        .title("面板磨砂")
        .default_width(570)
        .child(&body)
        .build()
}

fn main() -> glib::ExitCode {
    if std::env::args().any(|a| a == "--list") {
        for (id, name, _) in PANELS {
            println!("{id}\t{name}");
        }
        return glib::ExitCode::SUCCESS;
    }
    let app = gtk::Application::builder()
        .application_id("io.github.BlurAppShell")
        .build();
    app.connect_activate(|app| {
        if let Some(win) = app.active_window() {
            win.present()
        } else {
            window(app).present()
        }
    });
    app.run()
}

#[test]
fn update_owned_fields_only() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("rules.json");
    fs::write(
        &p,
        br#"{"other":{"note":"keep"},"layer:cosmic-app-grid":{"future":1}}"#,
    )
    .unwrap();
    let id = PANELS[0].0;
    save(&p, &[(id, false, 58)]).unwrap();
    let v = read(&p).unwrap();
    assert_eq!(v["other"]["note"], "keep");
    assert_eq!(v[id], json!({"future":1,"enabled":false,"opacity":58}));
    fs::write(&p, "broken").unwrap();
    assert!(save(&p, &[]).is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), "broken");
}

#[test]
#[ignore = "needs an isolated display and config"]
fn settings_window() {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id("io.github.BlurAppShell.Test")
        .build();
    app.register(None::<&gtk::gio::Cancellable>).unwrap();
    let win = window(&app);
    win.present();
    let button = win
        .child()
        .unwrap()
        .last_child()
        .unwrap()
        .last_child()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    button.emit_clicked();
    let v = read(&glib::user_config_dir().join("blur-app-shell/rules.json")).unwrap();
    for (id, _, opacity) in PANELS {
        assert_eq!(v[id]["opacity"], opacity);
    }
    win.close();
}
