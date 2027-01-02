// SPDX-License-Identifier: GPL-3.0-only
mod auth;
mod locker;
mod session;

use cosmic::iced;
use locker::Msg;
pub fn run(check: bool) -> iced::Result {
    let Some(user) = auth::user() else {
        std::process::exit(1)
    };
    if !std::path::Path::new("/etc/pam.d/cosmic-greeter").is_file() {
        eprintln!("缺少 COSMIC 的 PAM 配置。");
        std::process::exit(1)
    }
    if check {
        if let Err(e) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(session::check())
        {
            eprintln!("无法确认当前 Wayland 登录会话 {e}");
            std::process::exit(1)
        }
        println!("DAM Locker · 已确认本地 Wayland 会话和 PAM 文件。未请求锁屏。");
        if occupied() {
            eprintln!("已有锁屏客户端，拒绝同时运行。");
            std::process::exit(3)
        }
        return Ok(());
    }
    // Refuse to compete with the existing COSMIC session locker.
    if occupied() {
        eprintln!("已有锁屏正在运行，保留原入口。");
        std::process::exit(3)
    }
    locker::run(user)
}

fn occupied() -> bool {
    std::fs::read_dir("/proc")
        .expect("procfs")
        .flatten()
        .any(|p| {
            use std::os::unix::fs::MetadataExt;
            p.metadata()
                .is_ok_and(|m| m.uid() == unsafe { libc::getuid() })
                && p.file_name() != std::process::id().to_string().as_str()
                && std::fs::read_to_string(p.path().join("comm")).is_ok_and(|s| {
                    matches!(s.trim(), "cosmic-greeter" | "dam-locker" | "dam-greeter")
                })
        })
}
