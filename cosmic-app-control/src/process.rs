// SPDX-License-Identifier: GPL-3.0-only
use freedesktop_desktop_entry as fde;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::fs::MetadataExt,
    },
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
#[allow(dead_code)] // Shared resolver also provides a standalone batch lookup.
mod resolver {
    mod cosmic {
        pub mod desktop {
            pub use freedesktop_desktop_entry as fde;
        }
    }
    pub(super) fn rank(d: &fde::DesktopEntry, id: &str) -> Option<u8> {
        match_rank(d, id)
    }
    pub(super) fn info(
        id: &str,
        theme: &str,
        entries: &[fde::DesktopEntry],
        locales: &[String],
    ) -> DesktopInfo {
        resolve(id, theme, entries, locales)
    }
    include!("../../cosmic-icon-fix/resolver.rs");
}
type Pid = i32;
#[derive(Debug, Clone, PartialEq, Eq)]
struct Proc {
    pid: Pid,
    parent: Pid,
    start: u64,
    exe: PathBuf,
    group: String,
    inode: (u64, u64),
}
impl Proc {
    fn read(pid: Pid) -> Option<Self> {
        if pid <= 1 || pid == std::process::id() as i32 {
            return None;
        }
        let path = PathBuf::from(format!("/proc/{pid}"));
        if path.metadata().ok()?.uid() != unsafe { libc::getuid() } {
            return None;
        }
        let stat = fs::read_to_string(path.join("stat")).ok()?;
        let mut fields = stat.rsplit_once(") ")?.1.split_whitespace();
        let parent = fields.nth(1)?.parse().ok()?;
        let start = fields.nth(17)?.parse().ok()?;
        let exe = fs::read_link(path.join("exe")).ok()?;
        let meta = path.join("exe").metadata().ok()?;
        // An update can replace a running binary. Keep the old inode for identity.
        let exe = if meta.nlink() == 0 {
            PathBuf::from(exe.to_str()?.strip_suffix(" (deleted)")?)
        } else {
            exe
        };
        let group = fs::read_to_string(path.join("cgroup")).ok()?;
        Some(Self {
            pid,
            parent,
            start,
            exe,
            group,
            inode: (meta.dev(), meta.ino()),
        })
    }
    fn name(&self) -> &str {
        self.exe.file_name().and_then(|s| s.to_str()).unwrap_or("")
    }
    fn protected(&self) -> bool {
        matches!(
            self.name(),
            "" | "systemd"
                | "dbus-broker"
                | "dbus-daemon"
                | "cosmic-session"
                | "cosmic-comp"
                | "cosmic-panel"
                | "cosmic-workspaces"
                | "cosmic-app-control"
                | "cosmic-bg"
                | "cosmic-settings-daemon"
                | "cosmic-greeter"
                | "cosmic-files-applet"
                | "cosmic-osd"
                | "cosmic-osk"
                | "cosmic-notifications"
                | "Xwayland"
                | "Xorg"
                | "pipewire"
                | "wireplumber"
                | "fcitx5"
                | "bash"
                | "sh"
                | "zsh"
                | "fish"
                | "env"
                | "flatpak"
                | "bwrap"
                | "java"
                | "node"
                | "electron"
                | "ruby"
                | "perl"
        ) || self.name().starts_with("python")
            || self.name().starts_with("xdg-desktop-portal")
    }
}
// Only consider clients of a Wayland/X display. Map the two ends of each
// connected Unix socket by inode. Never use a process-name substring to kill.
fn clients(lines: &str, displays: &[String]) -> BTreeSet<Pid> {
    let mut servers = HashSet::new();
    let mut candidates = vec![];
    for line in lines.lines() {
        let cols: Vec<_> = line.split_whitespace().take(8).collect();
        if cols.len() != 8 || cols[0] != "u_str" || cols[1] != "ESTAB" {
            continue;
        }
        let (local, peer) = (cols[5], cols[7]);
        if displays
            .iter()
            .any(|d| d == cols[4].trim_start_matches('@'))
        {
            servers.insert((peer, local));
        } else if let Some((_, users)) = line.split_once("users:(") {
            for s in users.split(",pid=").skip(1) {
                if let Some(pid) = s.split(',').next().and_then(|x| x.parse().ok()) {
                    candidates.push(((local, peer), pid));
                }
            }
        }
    }
    candidates
        .into_iter()
        .filter_map(|(key, pid)| servers.contains(&key).then_some(pid))
        .collect()
}
fn display_clients() -> BTreeSet<Pid> {
    let mut displays = vec![];
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let name = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
        displays.push(Path::new(&runtime).join(name).display().to_string());
    }
    if let Some(x) = std::env::var("DISPLAY")
        .ok()
        .and_then(|s| s.strip_prefix(':')?.split('.').next()?.parse::<u32>().ok())
    {
        displays.push(format!("/tmp/.X11-unix/X{x}"));
    }
    Command::new("/usr/bin/ss")
        .arg("-xnpH")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| clients(&String::from_utf8_lossy(&o.stdout), &displays))
        .unwrap_or_default()
}
fn executable(entry: &fde::DesktopEntry) -> Option<PathBuf> {
    let args = shlex::split(entry.exec()?)?;
    let mut it = args.iter();
    let mut name = it.next()?;
    if name == "env" || name == "/usr/bin/env" {
        loop {
            name = it.next()?;
            if name == "-u" {
                it.next()?;
                continue;
            }
            if !name.contains('=') && !name.starts_with('-') {
                break;
            }
        }
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return path.canonicalize().ok();
    }
    if path.components().count() != 1 {
        return None;
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(path))
        .find(|p| p.is_file())?
        .canonicalize()
        .ok()
}
fn matches_app(p: &Proc, entry: &fde::DesktopEntry, exe: Option<&Path>) -> bool {
    if p.protected() {
        return false;
    }
    if let Some(id) = entry.flatpak() {
        return !id.is_empty()
            && p.group
                .contains(&format!("/app-flatpak-{}-", id.replace('-', r"\x2d")));
    }
    if exe == Some(&p.exe) {
        return true;
    }
    // Known wrappers start a different executable. Require its full path.
    let alias = match entry.appid.as_str() {
        "chatgpt" => "/usr/lib/chatgpt/ChatGPT",
        "google-chrome" | "com.google.Chrome" => "/opt/google/chrome/chrome",
        "dev.warp.Warp" => "/opt/warpdotdev/warp-terminal/warp",
        "wechat" | "com.tencent.WeChat" => "/opt/wechat/wechat",
        "cosmic-files" | "com.system76.CosmicFiles" => "/usr/bin/cosmic-files",
        "bennu" => {
            return p.exe
                == PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                    .join(".local/lib/bennu-hidden/bin/bennu")
                || p.exe == Path::new("/usr/bin/bennu");
        }
        _ => return false,
    };
    p.exe == Path::new(alias)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: String,
    pub desktop: PathBuf,
    roots: Vec<Proc>,
    members: Vec<Proc>,
}
impl Target {
    pub fn pids(&self) -> String {
        self.roots
            .iter()
            .map(|p| p.pid.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn count(&self) -> usize {
        self.members.len()
    }
    pub fn binary(&self) -> String {
        self.roots[0].exe.display().to_string()
    }
}
#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub icon: Option<PathBuf>,
    pub windows: usize,
    pub target: Option<Target>,
}
fn related(root: &Proc, p: &Proc) -> bool {
    if p.protected() || p.group != root.group {
        return false;
    }
    if p.exe == root.exe {
        return true;
    }
    // Include bundled helpers only, never arbitrary terminal jobs or a shared session.
    let Some(dir) = root.exe.parent() else {
        return false;
    };
    (dir.components().count() >= 4 || (dir.starts_with("/opt") && dir != Path::new("/opt")))
        && !dir.ends_with("bin")
        && p.exe.starts_with(dir)
}
fn family(roots: &[Proc], table: &[Proc]) -> Vec<Proc> {
    let mut result = roots.to_vec();
    loop {
        let before = result.len();
        for p in table {
            if result.iter().any(|m| m.pid == p.pid) {
                continue;
            }
            if result.iter().any(|m| m.pid == p.parent && related(m, p)) {
                result.push(p.clone())
            }
        }
        if result.len() == before {
            break;
        }
    }
    result
}
pub fn scan(ids: &[String]) -> Vec<Row> {
    let clients = display_clients();
    let mut table: Vec<_> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|p| Proc::read(p.file_name().to_str()?.parse().ok()?))
        .collect();
    table.sort_by_key(|p| p.pid);
    let mut groups = BTreeMap::new();
    for id in ids {
        *groups
            .entry(
                id.trim()
                    .strip_suffix(".desktop")
                    .unwrap_or(id.trim())
                    .to_string(),
            )
            .or_insert(0) += 1;
    }
    let locales = fde::get_languages_from_env();
    let mut seen = HashSet::new();
    let entries: Vec<_> = fde::Iter::new(fde::default_paths())
        .filter_map(|p| fde::DesktopEntry::from_path(p, Some(&locales)).ok())
        .filter(|e| seen.insert(e.appid.clone()) && !e.hidden())
        .collect();
    let theme = cosmic::icon_theme::default();
    let mut rows = vec![];
    for (id, windows) in groups {
        let info = resolver::info(&id, &theme, &entries, &locales);
        let name = if info.name.is_empty() {
            "未标识应用".to_owned()
        } else {
            info.name
        };
        let target = (|| {
            let (rank, entry) = entries
                .iter()
                .filter_map(|d| resolver::rank(d, &id).map(|r| (r, d)))
                .min_by_key(|x| x.0)?;
            if rank >= 4
                || !entry.path.is_absolute()
                || entries
                    .iter()
                    .filter(|d| resolver::rank(d, &id) == Some(rank))
                    .count()
                    != 1
            {
                return None;
            }
            if entry
                .exec()?
                .split_whitespace()
                .any(|arg| arg.starts_with("--app-id=") || arg.starts_with("--app="))
            {
                return None;
            }
            let exe = executable(entry);
            let all: Vec<_> = table
                .iter()
                .filter(|p| clients.contains(&p.pid) && matches_app(p, entry, exe.as_deref()))
                .cloned()
                .collect();
            let roots: Vec<_> = all
                .iter()
                .filter(|p| !all.iter().any(|x| x.pid == p.parent))
                .cloned()
                .collect();
            if roots.is_empty() {
                return None;
            }
            let members = family(&roots, &table);
            Some(Target {
                id: id.clone(),
                desktop: entry.path.clone(),
                roots,
                members,
            })
        })();
        rows.push(Row {
            id,
            name,
            icon: info.icon,
            windows,
            target,
        })
    }
    // Two different window IDs may use one executable (e.g. web apps).
    let mut owners = BTreeMap::new();
    for t in rows.iter().filter_map(|r| r.target.as_ref()) {
        for p in &t.members {
            *owners.entry(p.pid).or_insert(0) += 1;
        }
    }
    for r in &mut rows {
        if r.target
            .as_ref()
            .is_some_and(|t| t.members.iter().any(|p| owners[&p.pid] > 1))
        {
            r.target = None;
        }
    }
    rows.sort_by_key(|r| r.name.to_lowercase());
    rows
}
fn pin(p: &Proc) -> Result<OwnedFd, String> {
    // pidfd pins a specific process across PID reuse. No numeric kill fallback.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, p.pid, 0u32) };
    if fd < 0 {
        return Err("进程已退出或无法验证".into());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    if Proc::read(p.pid).as_ref() != Some(p) || p.protected() {
        return Err("进程身份已变化，已取消".into());
    }
    Ok(fd)
}
fn stop(procs: &[Proc]) -> Result<(), String> {
    let handles = procs.iter().map(pin).collect::<Result<Vec<_>, _>>()?;
    for fd in &handles {
        if unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                fd.as_raw_fd(),
                libc::SIGKILL,
                std::ptr::null::<libc::siginfo_t>(),
                0u32,
            )
        } < 0
            && std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
        {
            return Err("部分进程无法退出，请检查权限".into());
        }
    }
    let end = Instant::now() + Duration::from_secs(3);
    for fd in handles {
        let mut f = libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe {
            libc::poll(
                &mut f,
                1,
                end.saturating_duration_since(Instant::now()).as_millis() as i32,
            )
        } <= 0
            || f.revents & libc::POLLIN == 0
        {
            return Err("仍在等待退出，已取消后续操作".into());
        }
    }
    Ok(())
}
pub fn act(target: Target, restart: bool, ids: Vec<String>) -> Result<(), String> {
    let rows = scan(&ids);
    if rows
        .iter()
        .find(|r| r.id == target.id)
        .and_then(|r| r.target.as_ref())
        != Some(&target)
    {
        return Err("进程列表已变化，请重新选择".into());
    }
    stop(&target.members)?;
    if restart {
        let result = Command::new("/usr/bin/gio")
            .arg("launch")
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env_remove("DESKTOP_STARTUP_ID")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .arg(target.desktop)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("X_PRIVILEGED_WAYLAND_SOCKET")
            .env_remove("COSMIC_PANEL_NAME")
            .status();
        if !result.is_ok_and(|s| s.success()) {
            return Err("已退出，但启动失败".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    #[test]
    fn only_clients_of_this_display() {
        let lines = "u_str ESTAB 0 0 /run/user/1/wayland-1 99 * 42
u_str ESTAB 0 0 * 42 * 99 users:((\"a\",pid=34,fd=5))
u_str ESTAB 0 0 /tmp/wayland-1 20 * 21
u_str ESTAB 0 0 * 21 * 20 users:((\"b\",pid=35,fd=5))
u_str ESTAB 0 0 @/tmp/.X11-unix/X1 31 * 32
u_str ESTAB 0 0 * 32 * 31 users:((\"c\",pid=36,fd=5))";
        assert_eq!(
            clients(
                lines,
                &["/run/user/1/wayland-1".into(), "/tmp/.X11-unix/X1".into()]
            ),
            BTreeSet::from([34, 36])
        );
    }
    #[test]
    fn limit_family_to_bundle_descendants() {
        let create = |pid, parent, exe: &str, group: &str| Proc {
            pid,
            parent,
            exe: exe.into(),
            group: group.into(),
            inode: (1, 1),
            start: 1,
        };
        let root = create(3, 2, "/opt/example/app", "group");
        let table = [
            create(4, 3, "/opt/example/renderer", "group"),
            create(5, 4, "/opt/example/app", "group"),
            create(6, 3, "/opt/example/app", "other"),
            create(7, 3, "/usr/bin/other", "group"),
            create(8, 3, "/opt/example/cosmic-panel", "group"),
            create(9, 2, "/opt/example/app", "group"),
        ];
        assert_eq!(
            family(&[root], &table)
                .iter()
                .map(|p| p.pid)
                .collect::<Vec<_>>(),
            [3, 4, 5]
        );
    }
    #[test]
    fn reject_stale_pid_then_stop_only_our_child() {
        let spawn = || Command::new("/usr/bin/sleep").arg("10").spawn().unwrap();
        let mut child = spawn();
        let mut neighbor = spawn();
        let actual = Proc::read(child.id() as i32).unwrap();
        let mut stale = actual.clone();
        stale.start += 1;
        assert!(stop(&[stale]).is_err());
        assert!(child.try_wait().unwrap().is_none());
        stop(&[actual]).unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
        assert!(neighbor.try_wait().unwrap().is_none());
        neighbor.kill().unwrap();
        neighbor.wait().unwrap();
    }
}
