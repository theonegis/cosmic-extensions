// SPDX-License-Identifier: GPL-3.0-only
//! Optional per-user COSMIC session entry. No UI or authentication here.
use std::{
    env, fs, io,
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::Duration,
};
use zbus::{Connection, Proxy};

const ORIGINAL: &str = "/usr/bin/cosmic-greeter";
const DAM: &str = "/usr/local/lib/dam-greeter/dam-greeter";

fn session() -> Option<(String, PathBuf)> {
    let parent = unsafe { libc::getppid() };
    let uid = unsafe { libc::getuid() };
    if uid == 0
        || uid != unsafe { libc::geteuid() }
        || env::var_os("GREETD_SOCK").is_some()
        || env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland")
        || env::var_os("WAYLAND_DISPLAY").is_none()
        || fs::read_link(format!("/proc/{parent}/exe")).ok()?
            != Path::new("/usr/bin/cosmic-session")
    {
        return None;
    }
    let id = env::var("XDG_SESSION_ID").ok()?;
    let root = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let meta = root.symlink_metadata().ok()?;
    if id.is_empty()
        || !id.bytes().all(|c| c.is_ascii_alphanumeric())
        || !root.is_absolute()
        || !meta.is_dir()
        || meta.uid() != uid
        || meta.mode() & 0o077 != 0
    {
        return None;
    }
    Some((id, root))
}

fn first(root: &Path, id: &str) -> io::Result<bool> {
    // A new logind session gets a new ID. Never remove this on a crash.
    match fs::File::create_new(root.join(format!("dam-lock-entry-{id}"))) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

// Only on crash. Stock COSMIC does not replay a Lock signal received by
// a previous client. Wait for its logind inhibitor before requesting a lock.
async fn relock(pid: u32, id: &str) -> zbus::Result<()> {
    let conn = Connection::system().await?;
    let mgr = Proxy::new(
        &conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    type Inhibitor = (String, String, String, String, u32, u32);
    for _ in 0..80 {
        if unsafe { libc::getppid() } as u32 != pid {
            return Ok(());
        }
        let entries: Vec<Inhibitor> = match mgr.call("ListInhibitors", &()).await {
            Ok(v) => v,
            Err(_) => {
                // Do not drop the request if a policy hides inhibitor metadata.
                tokio::time::sleep(Duration::from_secs(2)).await;
                break;
            }
        };
        if entries.iter().any(|(what, _, _, mode, uid, p)| {
            *p == pid && *uid == unsafe { libc::getuid() } && what == "sleep" && mode == "delay"
        }) {
            // Stock subscribes just after obtaining the descriptor.
            tokio::time::sleep(Duration::from_millis(300)).await;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if unsafe { libc::getppid() } as u32 == pid {
        mgr.call::<_, _, ()>("LockSession", &(id,)).await?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args == ["--recover-lock"] {
        let pid = unsafe { libc::getppid() } as u32;
        if fs::read_to_string(format!("/proc/{pid}/comm"))
            .is_ok_and(|s| s.trim() == "cosmic-greeter")
            && let Ok(id) = env::var("XDG_SESSION_ID")
            && let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            && let Ok(Ok(())) = rt.block_on(async {
                tokio::time::timeout(Duration::from_secs(12), relock(pid, &id)).await
            })
        {
            return ExitCode::SUCCESS;
        }
        eprintln!("无法重新发送锁屏请求，请从文字终端运行 loginctl lock-session 指定图形会话。");
        return ExitCode::FAILURE;
    }
    if args.is_empty()
        && let Some((id, root)) = session()
    {
        match first(&root, &id) {
            Ok(true) => {
                let e = Command::new(DAM).arg("--session").exec();
                eprintln!("DAM 锁屏无法启动，使用原版: {e}");
            }
            Ok(false) => {
                eprintln!("锁屏客户端退出，本次会话回退到 COSMIC 并重新锁定。");
                if let Err(e) =
                    env::current_exe().and_then(|p| Command::new(p).arg("--recover-lock").spawn())
                {
                    eprintln!("无法启动锁屏恢复任务: {e}");
                }
            }
            Err(e) => eprintln!("无法记录会话状态，使用原版: {e}"),
        }
    }
    let e = Command::new(ORIGINAL).args(args).exec();
    eprintln!("无法启动系统锁屏: {e}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_one_attempt_per_session() {
        let d = tempfile::tempdir().unwrap();
        assert!(super::first(d.path(), "3").unwrap());
        assert!(!super::first(d.path(), "3").unwrap());
        assert!(super::first(d.path(), "4").unwrap());
    }
}
