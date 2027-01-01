// SPDX-License-Identifier: GPL-3.0-only
mod bridge;
mod rules;
mod startup;
mod wire;

use anyhow::{Context, Result, ensure};
use bridge::controls::{self, Profile};
use nix::{
    errno::Errno,
    poll::{PollFd, PollFlags as F, PollTimeout, poll},
    sys::{
        inotify::{AddWatchFlags as Watch, InitFlags, Inotify},
        socket::{getsockopt, sockopt::PeerCredentials},
    },
    unistd::Uid,
};
use std::{
    env,
    io::{Read, Write},
    os::{
        fd::AsFd,
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    thread,
};

fn ready(fd: &PollFd, flag: F) -> bool {
    fd.revents().unwrap_or(F::empty()).intersects(flag)
}
fn wait(fds: &mut [PollFd]) -> Result<()> {
    loop {
        match poll(fds, PollTimeout::NONE) {
            Err(Errno::EINTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(_) => return Ok(()),
        }
    }
}

fn relay(
    client: UnixStream,
    upstream: &Path,
    path: &Path,
    trace: bool,
    warp: bool,
    blur: bool,
    profile: Option<&'static Profile>,
) -> Result<()> {
    ensure!(
        getsockopt(&client, PeerCredentials)?.uid() == Uid::effective().as_raw(),
        "unexpected peer"
    );
    let host = UnixStream::connect(upstream)?;
    client.set_nonblocking(true)?;
    host.set_nonblocking(true)?;
    let watch = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC)?;
    if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
        let flags =
            Watch::IN_CLOSE_WRITE | Watch::IN_MOVED_TO | Watch::IN_DELETE | Watch::IN_MOVED_FROM;
        watch.add_watch(parent, flags)?;
        if profile.is_some() {
            for dir in controls::themes(path) {
                let _ = watch.add_watch(dir.as_path(), flags);
            }
        }
    }
    let mut link = bridge::Relay::new(
        if blur {
            rules::load(path).unwrap_or_default()
        } else {
            Default::default()
        },
        trace,
    )?;
    link.warp = warp;
    link.profile = profile;
    if let Some(profile) = profile {
        link.style = controls::style(path, profile);
    }
    let (mut requests, mut events) = (wire::Buffer::default(), wire::Buffer::default());
    loop {
        link.up.flush(&host)?;
        link.down.flush(&client)?;
        let mut fds = [
            PollFd::new(client.as_fd(), link.down.want(link.up.room())),
            PollFd::new(
                host.as_fd(),
                link.up.want(link.down.room() && link.up.room()),
            ),
            PollFd::new(watch.as_fd(), F::POLLIN),
        ];
        wait(&mut fds)?;
        if ready(&fds[2], F::POLLIN) {
            watch.read_events()?;
            if let Some(profile) = link.profile {
                link.style = controls::style(path, profile);
            }
            if blur && let Ok(rules) = rules::load(path) {
                link.update(rules)
            }
        }
        for (i, sock, input) in [(1, &host, &mut events), (0, &client, &mut requests)] {
            if ready(&fds[i], F::POLLIN) {
                if !input.read(sock)? {
                    return Ok(());
                }
                link.process(input, i == 1)?;
            } else if ready(&fds[i], F::POLLERR | F::POLLHUP | F::POLLNVAL) {
                return Ok(());
            }
        }
    }
}

fn run() -> Result<u8> {
    let mut args = env::args_os().skip(1);
    use std::os::unix::{fs::PermissionsExt, process::CommandExt};
    let home = PathBuf::from(env::var_os("HOME").context("no home")?);
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let path = config.join("blur-app-shell/rules.json");
    let opt = args
        .next()
        .context("usage: cosmic-native-blur [--app ID] -- PROGRAM [ARGS]")?;
    if opt == "--check" {
        println!(
            "原生 Wayland 磨砂 · 启用的应用 ID 和别名共 {} 个。\n磨砂强度跟随系统主题，整个窗口的不透明度可单独调整。首次开启后请完全退出应用，再从应用程序列表启动。",
            rules::load(&path)?.len()
        );
        return Ok(0);
    }
    let app = if opt == "--app" {
        let id = args.next().context("missing desktop ID")?;
        ensure!(args.next().is_some_and(|s| s == "--"), "missing --");
        Some(rules::key(&id.to_string_lossy()))
    } else {
        ensure!(opt == "--", "expected -- PROGRAM");
        None
    };
    let mut cmd = Command::new(args.next().context("missing application")?);
    let args: Vec<_> = args.collect();
    // A managed desktop entry must remain launchable in other sessions and
    // when its rule is disabled, invalid, or a relay is already in use.
    let warp = app.as_deref() == Some(bridge::warp::ID);
    let profile = app.as_deref().and_then(Profile::lookup);
    let controls = profile.and_then(|p| controls::style(&path, p)).is_some();
    let mut blur = true;
    let setup = (|| -> Result<_> {
        let runtime =
            PathBuf::from(env::var_os("XDG_RUNTIME_DIR").context("no runtime directory")?);
        let upstream = runtime.join(env::var_os("WAYLAND_DISPLAY").context("no Wayland display")?);
        ensure!(
            upstream.exists() && env::var_os("WAYLAND_SOCKET").is_none(),
            "no usable display"
        );
        if let Some(id) = &app {
            ensure!(
                !upstream
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|p| p.as_encoded_bytes().starts_with(b"dam-blur-")),
                "already relayed"
            );
            blur = !config.join("blur-app-shell/disable-native").exists();
            ensure!(
                warp || controls || (blur && rules::load(&path)?.contains_key(id)),
                "disabled"
            );
            // During migration the previous, still-running compositor already
            // applies these rules. Never double the effect before the next login.
            let socket = UnixStream::connect(&upstream)?;
            let pid = getsockopt(&socket, PeerCredentials)?.pid();
            if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe"))
                && exe.starts_with(home.join(".local/lib/blur-app-shell"))
            {
                ensure!(warp || controls, "previous compositor");
                blur = false;
            }
        }
        let dir = tempfile::Builder::new()
            .prefix("dam-blur-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in(&runtime)?;
        let socket = dir.path().join("wayland");
        let listener = UnixListener::bind(&socket)?;
        Ok((dir, socket, listener, upstream))
    })();
    let (_dir, socket, listener, upstream) = match setup {
        Ok(v) => v,
        Err(_) if app.is_some() => return Err(cmd.args(args).exec().into()),
        Err(e) => return Err(e),
    };
    let trace = env::var_os("DAM_BLUR_TRACE").is_some();
    if app.as_deref() == Some("google-chrome")
        && !args
            .iter()
            .any(|v| v.as_encoded_bytes().starts_with(b"--ozone-platform="))
        && matches!(
            Path::new(cmd.get_program())
                .file_name()
                .and_then(|s| s.to_str()),
            Some("google-chrome" | "google-chrome-stable")
        )
    {
        cmd.arg("--ozone-platform=wayland");
    }
    cmd.args(args);
    let mut child = cmd
        .env_remove("WAYLAND_SOCKET")
        .env("WAYLAND_DISPLAY", &socket)
        .spawn()?;
    // Child launchers can exit while a real application still has a connection.
    let (mut rx, tx) = UnixStream::pair()?;
    let mut wake = tx.try_clone()?;
    let waiter = thread::spawn(move || {
        let status = child.wait();
        let _ = wake.write_all(&[1]);
        status
    });
    let mut active = 0;
    let mut exited = false;
    loop {
        let mut fds = [
            PollFd::new(listener.as_fd(), F::POLLIN),
            PollFd::new(rx.as_fd(), F::POLLIN),
        ];
        wait(&mut fds)?;
        if ready(&fds[0], F::POLLIN) {
            let (client, _) = listener.accept()?;
            if active < 64 {
                let (p, u, mut done) = (path.clone(), upstream.clone(), tx.try_clone()?);
                active += 1;
                thread::spawn(move || {
                    if let Err(e) = relay(client, &u, &p, trace, warp, blur, profile)
                        && trace
                    {
                        eprintln!("native-blur: {e:#}")
                    }
                    let _ = done.write_all(&[0]);
                });
            }
        }
        if ready(&fds[1], F::POLLIN) {
            let mut event = [0];
            rx.read_exact(&mut event)?;
            if event[0] == 1 {
                exited = true
            } else {
                active -= 1
            }
        }
        if exited && active == 0 {
            break;
        }
    }
    Ok(waiter.join().unwrap()?.code().unwrap_or(1) as u8)
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("cosmic-native-blur: {e:#}");
            ExitCode::FAILURE
        }
    }
}
