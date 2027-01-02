// SPDX-License-Identifier: GPL-3.0-only
//! Separate test executable. No real account or PAM transaction.
#[path = "../src/locker.rs"]
mod locker;
#[path = "../src/session.rs"]
mod session;
#[path = "../src/view.rs"]
mod view;
use locker::{Locker, Msg};
mod auth {
    use std::ffi::CString;
    pub struct User {
        pub login: CString,
        pub name: String,
    }
    pub fn verify(secret: zeroize::Zeroizing<String>) -> bool {
        secret.as_str() == "xyz"
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() != Some("--nested") {
        return;
    }
    let home = std::env::var("HOME").unwrap();
    assert!(home.starts_with("/tmp/dam-locker-test-"));
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert_eq!(rt, format!("{home}/run"));
    assert!(
        std::env::var("WAYLAND_DISPLAY")
            .unwrap()
            .starts_with(&format!("{rt}/wayland-"))
    );
    assert_eq!(
        std::env::var("DBUS_SYSTEM_BUS_ADDRESS"),
        std::env::var("DBUS_SESSION_BUS_ADDRESS")
    );
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(session::check())
        .unwrap();
    locker::run(auth::User {
        login: c"dam-example".into(),
        name: "本地用户".into(),
    })
    .unwrap()
}
