// SPDX-License-Identifier: GPL-3.0-only
//! Forward the stock panel connection. Never read buffer contents or delay
//! configure, frame callbacks, commits, input events or buffer releases.
#[allow(dead_code)]
#[path = "../../blur-app-shell/native/src/wire.rs"]
mod wire;
use anyhow::{Result, ensure};
use nix::{
    fcntl::{FcntlArg, FdFlag, fcntl},
    poll::{PollFd, PollFlags as F, PollTimeout, poll},
};
use std::{
    collections::{HashMap, HashSet},
    env,
    os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd},
    os::unix::net::UnixStream,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::Command,
};
use wire::{Buffer, get, string};

#[derive(Default)]
struct Gate {
    objects: HashMap<u32, (&'static str, u32)>,
    waiting: HashSet<u32>,
    // surface -> (effect, region, pending region.destroy). A region is
    // copied by set_blur_region, so retain it only while it stays immutable.
    held: HashMap<u32, (u32, u32, bool)>,
}
impl Gate {
    fn flush(&mut self, s: u32, apply: bool, dst: &mut Buffer) {
        if let Some((effect, region, destroy)) = self.held.remove(&s) {
            if apply {
                dst.send(effect, 1, &[region]);
            }
            if destroy {
                dst.send(region, 0, &[]);
            }
        }
    }
    fn release_users(&mut self, region: u32, dst: &mut Buffer) {
        if let Some((&s, _)) = self.held.iter().find(|(_, (_, r, _))| *r == region) {
            self.flush(s, true, dst);
        }
    }
    fn event(&mut self, b: &[u8]) -> Result<()> {
        let id = get(b, 0)?;
        let op = get(b, 4)? & 65535;
        if id == 1 && op == 1 {
            self.objects.remove(&get(b, 8)?);
        } else if op == 0
            && let Some(&("params", tiny)) = self.objects.get(&id)
        {
            // Asynchronous linux-dmabuf.create returns a server-owned id.
            self.objects.insert(get(b, 8)?, ("buffer", tiny));
        }
        Ok(())
    }
    fn filter(&mut self, b: &[u8], dst: &mut Buffer) -> Result<()> {
        let id = get(b, 0)?;
        let op = get(b, 4)? & 65535;
        let (kind, s) = self.objects.get(&id).copied().unwrap_or_default();
        let a = || get(b, 8);
        let second = || get(b, 12);
        match (kind, op) {
            ("display", 1) => {
                self.objects.insert(a()?, ("registry", 0));
            }
            ("registry", 0) => {
                let name = match string(b, 12)? {
                    "wl_shm" => "shm",
                    "xdg_wm_base" => "wm",
                    "ext_background_effect_manager_v1" => "manager",
                    "wl_compositor" => "compositor",
                    "zwp_linux_dmabuf_v1" => "dma",
                    _ => "unknown",
                };
                self.objects.insert(get(b, b.len() - 4)?, (name, 0));
            }
            ("compositor", 0) => {
                self.objects.insert(a()?, ("surface", 0));
            }
            ("shm", 0) => {
                self.objects.insert(a()?, ("pool", 0));
            }
            ("dma", 1) => {
                self.objects.insert(a()?, ("params", 0));
            }
            ("pool", 0) | ("params", 3) => {
                let pos = if kind == "pool" { 16 } else { 12 };
                let tiny = get(b, pos)? <= 4 && get(b, pos + 4)? <= 4;
                self.objects.insert(a()?, ("buffer", tiny as u32));
            }
            ("params", 2) => {
                let tiny = a()? <= 4 && second()? <= 4;
                self.objects.insert(id, ("params", tiny as u32));
            }
            ("buffer", 0) if id >= 0xff000000 => {
                self.objects.remove(&id);
            }
            ("wm", 2) => {
                self.objects.insert(a()?, ("xdg", second()?));
            }
            ("xdg", 0) => {
                self.flush(s, false, dst);
                self.waiting.remove(&s);
            }
            ("xdg", 2) => {
                self.waiting.insert(s);
            }
            ("manager", 1) => {
                self.objects.insert(a()?, ("effect", second()?));
            }
            ("effect", 1) if self.waiting.contains(&s) => {
                self.flush(s, false, dst);
                let r = a()?;
                if r != 0 {
                    // If two surfaces share a region, restore the earlier
                    // request first. Never destroy a region still in use.
                    self.release_users(r, dst);
                    self.held.insert(s, (id, r, false));
                    return Ok(());
                }
            }
            ("effect", 1) if a()? != 0 => {
                self.release_users(a()?, dst);
            }
            ("effect", 0) => {
                self.flush(s, false, dst);
            }
            ("surface", 0) => {
                self.flush(id, false, dst);
                self.waiting.remove(&id);
            }
            ("surface", 1) if self.waiting.contains(&id) && a()? != 0 => {
                // Unknown buffer formats pass through immediately. A 1x1
                // logical placeholder can grow to a few pixels at HiDPI.
                if self.objects.get(&a()?) != Some(&("buffer", 1)) {
                    self.flush(id, true, dst);
                    self.waiting.remove(&id);
                }
            }
            _ => {}
        }
        if let Some((&surface, _)) = self.held.iter().find(|(_, (_, region, _))| *region == id) {
            if op == 0 {
                self.held.get_mut(&surface).unwrap().2 = true;
                return Ok(());
            }
            self.flush(surface, true, dst);
        }
        dst.bytes.extend(b);
        Ok(())
    }
}
// The session supervisor must keep tracking /usr/bin/cosmic-panel, not
// the relay. Create the connection in the exec'ing process (peer credentials)
// and give just these two sockets to a helper on stdin and stdout.
fn connect() -> Result<UnixStream> {
    let display = env::var_os("WAYLAND_DISPLAY")
        .map(PathBuf::from)
        .unwrap_or_else(|| "wayland-0".into());
    let host = UnixStream::connect(
        PathBuf::from(
            env::var_os("XDG_RUNTIME_DIR")
                .ok_or_else(|| anyhow::anyhow!("no runtime directory"))?,
        )
        .join(display),
    )?;
    let (panel, child) = UnixStream::pair()?;
    let mut cmd = Command::new(env::current_exe()?);
    cmd.arg("--relay")
        .stdin(OwnedFd::from(panel))
        .stdout(OwnedFd::from(host))
        .env_remove("PANEL_NOTIFICATIONS_FD")
        .env_remove("WAYLAND_DEBUG");
    // Do not keep session, notification or launcher descriptors alive.
    unsafe {
        cmd.pre_exec(|| {
            if nix::libc::syscall(
                nix::libc::SYS_close_range,
                3u32,
                u32::MAX,
                nix::libc::CLOSE_RANGE_CLOEXEC,
            ) < 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let _worker = cmd.spawn()?;
    fcntl(&child, FcntlArg::F_SETFD(FdFlag::empty()))?;
    Ok(child)
}
fn main() -> Result<()> {
    match env::args_os().nth(1).as_deref().and_then(|s| s.to_str()) {
        Some("--check") => return check(),
        Some("--relay") => {
            // SAFETY: created above via Stdio. This helper never uses standard I/O.
            let (panel, host) = unsafe { (UnixStream::from_raw_fd(0), UnixStream::from_raw_fd(1)) };
            let result = relay(panel, host);
            if result.as_ref().is_err_and(|e| {
                !matches!(
                    e.downcast_ref::<nix::errno::Errno>(),
                    Some(nix::errno::Errno::EPIPE | nix::errno::Errno::ECONNRESET)
                )
            }) && let Some(dir) = env::var_os("XDG_RUNTIME_DIR")
            {
                let _ =
                    std::fs::File::create_new(PathBuf::from(dir).join("cosmic-panel-frost.failed"));
            }
            return result;
        }
        _ => {}
    }
    let mut cmd = Command::new("/usr/bin/cosmic-panel");
    cmd.args(env::args_os().skip(1));
    let socket = if env::var_os("WAYLAND_SOCKET").is_none() {
        connect()
            .map_err(|e| eprintln!("panel frost unavailable: {e}"))
            .ok()
    } else {
        None
    };
    if let Some(ref c) = socket {
        cmd.env("WAYLAND_SOCKET", c.as_raw_fd().to_string());
    }
    Err(cmd.exec().into())
}

fn relay(panel: UnixStream, host: UnixStream) -> Result<()> {
    host.set_nonblocking(true)?;
    panel.set_nonblocking(true)?;
    let mut gate = Gate::default();
    gate.objects.insert(1, ("display", 0));
    let mut up = Buffer::default();
    let mut down = Buffer::default();
    let mut input = [Buffer::default(), Buffer::default()];
    'outer: loop {
        up.flush(&host)?;
        down.flush(&panel)?;
        let mut fds = [
            PollFd::new(panel.as_fd(), down.want(up.room())),
            PollFd::new(host.as_fd(), up.want(down.room())),
        ];
        match poll(&mut fds, PollTimeout::NONE) {
            Err(nix::errno::Errno::EINTR) => continue,
            other => {
                other?;
            }
        }
        for (i, sock) in [(1, &host), (0, &panel)] {
            if !fds[i]
                .revents()
                .unwrap_or(F::empty())
                .intersects(F::POLLIN | F::POLLHUP | F::POLLERR)
            {
                continue;
            }
            let src = &mut input[i];
            if !src.read(sock)? {
                break 'outer;
            }
            let mut offset = 0;
            while src.bytes.len() >= offset + 8 {
                let size = (get(&src.bytes, offset + 4)? >> 16) as usize;
                ensure!(size >= 8 && size.is_multiple_of(4));
                if src.bytes.len() < offset + size {
                    break;
                }
                let b = &src.bytes[offset..offset + size];
                if i == 0 {
                    gate.filter(b, &mut up)?
                } else {
                    gate.event(b)?;
                    down.bytes.extend(b);
                }
                offset += size;
            }
            if offset > 0 {
                src.bytes.drain(..offset);
                if i == 0 {
                    up.fds.append(&mut src.fds)
                } else {
                    down.fds.append(&mut src.fds)
                }
            }
        }
    }

    Ok(())
}

// Offline self-test for the launcher and DAM. No second session connection.
fn check() -> Result<()> {
    let mut gate = Gate::default();
    let mut out = Buffer::default();
    gate.objects.extend([
        (2, ("surface", 0)),
        (3, ("xdg", 2)),
        (4, ("manager", 0)),
        (5, ("pool", 0)),
    ]);
    for msg in [
        wire::message(3, 2, &[6, 0, 7]),
        wire::message(4, 1, &[8, 2]),
        wire::message(5, 0, &[9, 0, 1, 1, 4, 0]),
        wire::message(5, 0, &[10, 0, 80, 40, 320, 0]),
    ] {
        gate.filter(&msg, &mut out)?;
    }
    out.bytes.clear();
    let blur = wire::message(8, 1, &[11]);
    let destroy = wire::message(11, 0, &[]);
    let tiny = wire::message(2, 1, &[9, 0, 0]);
    let commit = wire::message(2, 6, &[]);
    let real = wire::message(2, 1, &[10, 0, 0]);
    for msg in [&blur, &destroy, &tiny, &commit, &real] {
        gate.filter(msg, &mut out)?;
    }
    ensure!(out.bytes == [tiny, commit, blur, destroy, real].concat());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wire::message;

    #[test]
    fn only_blur_waits_for_content() {
        check().unwrap();
    }

    #[test]
    fn cancel_and_reuse() -> Result<()> {
        for (id, op, args) in [
            (2, 0, vec![]),
            (3, 0, vec![]),
            (4, 0, vec![]),
            (4, 1, vec![0]),
        ] {
            let mut gate = Gate::default();
            gate.objects
                .extend([(2, ("surface", 0)), (3, ("xdg", 2)), (4, ("effect", 2))]);
            let mut out = Buffer::default();
            let cancel = message(id, op, &args);
            let destroy = message(8, 0, &[]);
            for m in [
                message(3, 2, &[5, 0, 7]),
                message(4, 1, &[8]),
                destroy.clone(),
                cancel.clone(),
            ] {
                gate.filter(&m, &mut out)?;
            }
            ensure!(gate.held.is_empty());
            ensure!(out.bytes == [message(3, 2, &[5, 0, 7]), destroy, cancel].concat());
            gate.event(&message(1, 1, &[id]))?;
            ensure!(!gate.objects.contains_key(&id));
        }
        Ok(())
    }

    #[test]
    fn dma_and_unknown_buffers() -> Result<()> {
        let mut gate = Gate::default();
        gate.objects
            .extend([(2, ("surface", 0)), (3, ("params", 0)), (4, ("effect", 2))]);
        gate.waiting.insert(2);
        let mut out = Buffer::default();
        gate.filter(&message(3, 2, &[2, 2, 0, 0]), &mut out)?;
        gate.event(&message(3, 0, &[0xff000001]))?;
        gate.filter(&message(4, 1, &[7]), &mut out)?;
        gate.filter(&message(2, 1, &[0xff000001, 0, 0]), &mut out)?;
        ensure!(gate.held.contains_key(&2));
        gate.filter(&message(0xff000001, 0, &[]), &mut out)?;
        ensure!(!gate.objects.contains_key(&0xff000001));
        gate.filter(&message(2, 1, &[99, 0, 0]), &mut out)?;
        ensure!(gate.held.is_empty() && gate.waiting.is_empty());
        Ok(())
    }
}
