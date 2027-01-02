// SPDX-License-Identifier: GPL-3.0-only
mod lock;
mod login;
mod session;

use cosmic::iced;
use dam_greeter::{avatar, theme};
use std::{env, fs};
fn main() -> iced::Result {
    // Do not log input or dump authentication data.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        std::process::exit(1)
    }
    let base = env::current_exe().unwrap().parent().unwrap().to_owned();
    let mode = env::args().nth(1);
    match mode.as_deref() {
        Some("--sync-theme") => {
            if let Err(e) = theme::sync(&base.join("palette")) {
                eprintln!("主题同步失败，保留现有配色。{e}");
                std::process::exit(1)
            }
        }
        Some("--check-avatar") => {
            let user = env::args()
                .nth(2)
                .or_else(|| fs::read_to_string(base.join("user")).ok());
            if user
                .as_deref()
                .and_then(|name| avatar::load(name.trim()))
                .is_none()
            {
                eprintln!("未能加载系统头像，将使用默认头像");
                std::process::exit(1)
            }
            println!("系统头像加载成功");
        }
        Some("--check") => {
            if !session::sessions().iter().any(|s| s.name == "COSMIC") {
                std::process::exit(1)
            }
        }
        Some("--check-locker") => return lock::run(true),
        Some("--session") if env::var_os("GREETD_SOCK").is_none() => return lock::run(false),
        None => return login::run(base),
        _ => std::process::exit(2),
    }
    Ok(())
}
