mod session;
use greetd_ipc::{AuthMessageType as Auth, Request, Response};
use gtk::{Align::*, Orientation::*, gdk, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    env, fs,
    os::unix::net::UnixStream,
    rc::Rc,
};

fn label(style: &str) -> gtk::Label {
    gtk::Label::builder().css_classes([style]).build()
}

fn portrait() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .width_request(96)
        .height_request(96)
        .halign(Center)
        .build();
    area.set_draw_func(|_, c, _, _| {
        use std::f64::consts::TAU;
        c.arc(48., 48., 46., 0., TAU);
        let sky = gtk::cairo::LinearGradient::new(30., 0., 64., 93.);
        sky.add_color_stop_rgb(0., 0.46, 0.77, 0.98);
        sky.add_color_stop_rgb(0.62, 0.83, 0.92, 0.96);
        sky.add_color_stop_rgb(1., 1., 0.81, 0.55);
        let _ = c.set_source(&sky);
        let _ = c.fill_preserve();
        c.clip();
        c.set_source_rgb(1., 0.96, 0.77);
        c.arc(62., 32., 10., 0., TAU);
        let _ = c.fill();
        for (x, y, r, g, b) in [
            (22., 31., 0.25, 0.49, 0.64),
            (82., 43., 0.09, 0.38, 0.50),
            (9., 55., 0.07, 0.25, 0.39),
        ] {
            c.set_source_rgb(r, g, b);
            c.move_to(-2., y + 27.);
            c.line_to(x, y);
            c.line_to(98., y + 34.);
            c.line_to(99., 99.);
            c.line_to(-2., 99.);
            let _ = c.fill();
        }
        c.set_source_rgba(1., 1., 1., 0.75);
        c.arc(48., 48., 45., 0., TAU);
        c.set_line_width(2.);
        let _ = c.stroke();
    });
    area
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    User,
    Secret,
    Visible,
    Busy,
}

struct Login {
    socket: RefCell<Option<UnixStream>>,
    stage: Cell<Step>,
    data: Vec<session::Session>,
    chooser: gtk::DropDown,
    name: gtk::Label,
    info: gtk::Label,
    secret: gtk::PasswordEntry,
    text: gtk::Entry,
    submit: gtk::Button,
    switch: gtk::Button,
    app: gtk::Application,
}
impl Login {
    fn show(&self, stage: Step, prompt: &str) {
        self.stage.set(stage);
        let secret = stage == Step::Secret;
        self.secret.set_text("");
        self.text.set_text("");
        self.secret.set_visible(secret);
        self.text.set_visible(!secret);
        self.submit.set_sensitive(true);
        self.switch.set_sensitive(stage != Step::User);
        self.chooser.set_sensitive(true);
        if secret {
            self.secret.set_placeholder_text(Some(prompt));
            self.secret.grab_focus();
        } else {
            self.text.set_placeholder_text(Some(prompt));
            self.text.grab_focus();
        }
    }
    fn submit(self: &Rc<Self>) {
        let request = match self.stage.get() {
            Step::User => {
                let user = self.text.text().trim().to_owned();
                if user.is_empty() {
                    return;
                }
                self.name.set_text(&user);
                Request::CreateSession { username: user }
            }
            Step::Visible => Request::PostAuthMessageResponse {
                response: Some(self.text.text().to_string()),
            },
            Step::Secret => Request::PostAuthMessageResponse {
                response: Some(self.secret.text().to_string()),
            },
            Step::Busy => return,
        };
        self.info.set_text("");
        self.dispatch(request);
    }
    fn dispatch(self: &Rc<Self>, mut req: Request) {
        let Some(mut sock) = self.socket.take() else {
            return;
        };
        self.stage.set(Step::Busy);
        self.text.set_text("");
        self.secret.set_text("");
        self.submit.set_sensitive(false);
        self.switch.set_sensitive(false);
        self.chooser.set_sensitive(false);
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let mut retry = false;
            let mut submitted = false;
            loop {
                let starting = matches!(req, Request::StartSession { .. });
                let cancel = matches!(req, Request::CancelSession);
                submitted |= matches!(req, Request::PostAuthMessageResponse { response: Some(_) });
                let Ok((connection, Some(response))) = gio::spawn_blocking(move || {
                    let result = session::exchange(&mut sock, req);
                    (sock, result)
                })
                .await
                else {
                    std::process::exit(1)
                };
                sock = connection;
                match response {
                    Response::Success if starting => {
                        ui.app.quit();
                        return;
                    }
                    Response::Success if cancel => {
                        ui.name.set_text("其他用户");
                        ui.info.set_text("");
                        ui.show(Step::User, "输入用户名");
                        break;
                    }
                    Response::Success => req = ui.data[ui.chooser.selected() as usize].start(),
                    Response::Error { .. } => {
                        if starting || cancel {
                            std::process::exit(1)
                        }
                        ui.info.set_text("登录未成功，请重试");
                        if retry || !submitted {
                            ui.name.set_text("其他用户");
                            ui.show(Step::User, "输入用户名");
                            break;
                        }
                        retry = true;
                        req = Request::CreateSession {
                            username: ui.name.text().to_string(),
                        };
                    }
                    Response::AuthMessage {
                        auth_message_type,
                        auth_message,
                    } => {
                        let msg = auth_message.trim();
                        match auth_message_type {
                            Auth::Secret | Auth::Visible => {
                                let secret = matches!(auth_message_type, Auth::Secret);
                                let prompt = if secret
                                    && matches!(
                                        msg.to_lowercase().trim_end_matches([':', '：']),
                                        "password" | "密码" | "口令"
                                    ) {
                                    "输入密码"
                                } else {
                                    msg
                                };
                                if prompt.chars().count() > 22 {
                                    ui.info.set_text(prompt);
                                }
                                ui.show(if secret { Step::Secret } else { Step::Visible }, prompt);
                                break;
                            }
                            Auth::Error | Auth::Info => {
                                ui.info.set_text(msg);
                                req = Request::PostAuthMessageResponse { response: None };
                            }
                        }
                    }
                }
            }
            ui.socket.replace(Some(sock));
        });
    }
}

fn open(app: &gtk::Application, base: &std::path::Path, user: &str) {
    let socket = UnixStream::connect(env::var_os("GREETD_SOCK").expect("greetd socket"))
        .expect("greetd unavailable");
    let display = gdk::Display::default().expect("Wayland");
    let css = gtk::CssProvider::new();
    css.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &display,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .deletable(false)
        .title("DAM")
        .build();
    let scene = gtk::Overlay::new();
    let image = gtk::Picture::for_filename(base.join("wallpaper.jpg"));
    image.set_content_fit(gtk::ContentFit::Cover);
    scene.set_child(Some(&image));
    let shade = gtk::Box::new(Vertical, 0);
    shade.add_css_class("shade");
    scene.add_overlay(&shade);
    let top = gtk::Box::builder()
        .orientation(Vertical)
        .valign(Start)
        .halign(Center)
        .margin_top(45)
        .build();
    let clock = label("time");
    let date = label("date");
    top.append(&date);
    top.append(&clock);
    scene.add_overlay(&top);
    let update = move || {
        if let Ok(now) = glib::DateTime::now_local() {
            let day = ["一", "二", "三", "四", "五", "六", "日"][now.day_of_week() as usize - 1];
            date.set_text(&format!(
                "{}月{}日  星期{}",
                now.month(),
                now.day_of_month(),
                day
            ));
            clock.set_text(&format!("{:02}:{:02}", now.hour(), now.minute()));
        }
        glib::ControlFlow::Continue
    };
    let _ = update();
    glib::timeout_add_seconds_local(1, update);
    let center = gtk::Box::builder()
        .orientation(Vertical)
        .valign(Center)
        .halign(Center)
        .margin_top(94)
        .build();
    center.append(&portrait());
    let name = label("user");
    name.set_text(user);
    center.append(&name);
    let field = gtk::Box::builder()
        .halign(Center)
        .spacing(6)
        .css_classes(["field"])
        .build();
    let secret = gtk::PasswordEntry::builder()
        .width_request(206)
        .placeholder_text("输入密码")
        .build();
    let text = gtk::Entry::builder()
        .width_request(206)
        .visible(false)
        .build();
    let submit = gtk::Button::builder().css_classes(["submit"]).build();
    let arrow = gtk::DrawingArea::builder()
        .width_request(20)
        .height_request(20)
        .build();
    arrow.set_draw_func(|_, c, w, h| {
        c.translate(w as f64 / 2., h as f64 / 2.);
        c.set_line_width(1.8);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        c.set_source_rgb(1., 1., 1.);
        c.move_to(-6., 0.);
        c.line_to(6., 0.);
        c.move_to(1., -5.);
        c.line_to(6., 0.);
        c.line_to(1., 5.);
        let _ = c.stroke();
    });
    submit.set_child(Some(&arrow));
    submit.update_property(&[gtk::accessible::Property::Label("登录")]);
    field.append(&text);
    field.append(&secret);
    field.append(&submit);
    center.append(&field);
    let info = label("notice");
    info.set_lines(3);
    info.set_max_width_chars(38);
    info.set_wrap(true);
    info.set_margin_top(12);
    center.append(&info);
    scene.add_overlay(&center);
    let data = session::sessions();
    assert!(!data.is_empty());
    let chooser =
        gtk::DropDown::from_strings(&data.iter().map(|x| x.name.as_str()).collect::<Vec<_>>());
    chooser.set_halign(End);
    chooser.set_valign(End);
    chooser.set_margin_end(28);
    chooser.set_margin_bottom(24);
    chooser.update_property(&[gtk::accessible::Property::Label("选择桌面")]);
    scene.add_overlay(&chooser);
    let switch = gtk::Button::builder()
        .label("切换用户")
        .css_classes(["switch"])
        .halign(Start)
        .valign(End)
        .margin_start(24)
        .margin_bottom(24)
        .build();
    scene.add_overlay(&switch);
    let ui = Rc::new(Login {
        socket: RefCell::new(Some(socket)),
        stage: Cell::new(Step::Busy),
        data,
        chooser,
        name,
        info,
        secret,
        text,
        submit,
        switch,
        app: app.clone(),
    });
    let a = ui.clone();
    ui.secret.connect_activate(move |_| a.submit());
    let a = ui.clone();
    ui.text.connect_activate(move |_| a.submit());
    let a = ui.clone();
    ui.submit.connect_clicked(move |_| a.submit());
    let a = ui.clone();
    ui.switch
        .connect_clicked(move |_| a.dispatch(Request::CancelSession));
    win.set_child(Some(&scene));
    win.fullscreen();
    win.present();
    ui.dispatch(Request::CreateSession {
        username: user.to_owned(),
    });
}

fn main() {
    // No saved credentials, core dumps, or command line password arguments.
    unsafe {
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
    let base = env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let user = if env::args().nth(1).as_deref() == Some("--check") {
        assert!(session::sessions().iter().any(|s| s.name == "COSMIC"));
        return;
    } else {
        fs::read_to_string(base.join("user")).expect("user")
    };
    let app = gtk::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |a| open(a, &base, user.trim()));
    let _ = app.run();
}
