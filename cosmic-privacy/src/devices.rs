use crate::model::*;
use inotify::{Inotify, WatchMask};
use std::{fs, os::unix::fs::MetadataExt, path::Path, time::Duration};

// Some native clients talk to V4L2 directly. An open file is not proof
// of recording, so describe it separately from a running PipeWire stream.
pub fn camera_users() -> Vec<Item> {
    let mut result = Vec::new();
    let Ok(procs) = fs::read_dir("/proc") else {
        return result;
    };
    for proc in procs.flatten() {
        let Ok(pid) = proc.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if !proc
            .metadata()
            .is_ok_and(|m| m.uid() == nix::unistd::getuid().as_raw())
        {
            continue;
        }
        let Ok(fds) = fs::read_dir(proc.path().join("fd")) else {
            continue;
        };
        if fds
            .flatten()
            .filter_map(|fd| fs::read_link(fd.path()).ok())
            .any(|p| is_camera(&p))
        {
            let app = executable(pid).unwrap_or_default();
            if !matches!(app.as_str(), "wireplumber" | "pipewire" | "pipewire-pulse") {
                result.push(Item::new(Kind::Camera, &app, pid, "V4L2 · 设备已打开"));
            }
        }
    }
    result
}
fn is_camera(p: &Path) -> bool {
    p.to_str()
        .and_then(|s| s.strip_prefix("/dev/video"))
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}
pub fn watch(tx: &crate::daemon::Tx) -> std::io::Result<()> {
    let mut monitor = Inotify::init()?;
    let mut buffer = [0u8; 8192];
    monitor.watches().add(
        "/dev",
        WatchMask::OPEN | WatchMask::CLOSE | WatchMask::CREATE | WatchMask::DELETE,
    )?;
    loop {
        if tx
            .blocking_send(crate::daemon::Event::Devices(camera_users()))
            .is_err()
        {
            return Ok(());
        }
        loop {
            if monitor.read_events_blocking(&mut buffer)?.any(|ev| {
                ev.name
                    .is_some_and(|name| is_camera(&Path::new("/dev").join(name)))
            }) {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(180));
    }
}
