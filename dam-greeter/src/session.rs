use greetd_ipc::{Request, Response, codec::SyncCodec};
use gtk::glib;
use std::{fs, os::unix::net::UnixStream, path::Path, time::Duration};
use zeroize::Zeroize;

pub struct Session {
    pub name: String,
    cmd: Vec<String>,
    env: Vec<String>,
}

impl Session {
    fn read(path: &Path) -> Option<Self> {
        const GROUP: &str = "Desktop Entry";
        let file = glib::KeyFile::new();
        file.load_from_file(path, glib::KeyFileFlags::NONE).ok()?;
        let get = |key| file.string(GROUP, key).ok().map(|x| x.to_string());
        if get("Type")? != "Application"
            || ["Hidden", "NoDisplay"]
                .iter()
                .any(|k| file.boolean(GROUP, k) == Ok(true))
        {
            return None;
        }
        let name = get("Name")?;
        let mut env = vec!["XDG_SESSION_TYPE=wayland".to_owned()];
        if let Some(names) = get("DesktopNames") {
            let names = names.trim_end_matches(';').replace(';', ":");
            env.push(format!("XDG_CURRENT_DESKTOP={names}"));
            env.push(format!("XDG_SESSION_DESKTOP={}", names.split(':').next()?));
        }
        // Only packaged Wayland sessions. Never accept commands from the login UI.
        let args = glib::shell_parse_argv(get("Exec")?).ok()?;
        let mut cmd = vec!["/usr/bin/env".to_owned()];
        cmd.extend(env.iter().cloned());
        for s in args {
            let arg = s.into_string().ok()?;
            if arg.is_empty()
                || !arg
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/-_.:=+,@".contains(&c))
            {
                return None;
            }
            cmd.push(arg);
        }
        Some(Self { name, cmd, env })
    }
    pub fn start(&self) -> Request {
        Request::StartSession {
            cmd: self.cmd.clone(),
            env: self.env.clone(),
        }
    }
}

pub fn sessions() -> Vec<Session> {
    let mut all = Vec::new();
    if let Ok(entries) = fs::read_dir("/usr/share/wayland-sessions") {
        for file in entries.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|e| e == "desktop")
                && let Some(s) = Session::read(&path)
            {
                all.push(s);
            }
        }
    }
    all.sort_by_key(|s| (s.name != "COSMIC", s.name.clone()));
    all
}

pub fn exchange(s: &mut UnixStream, mut request: Request) -> Option<Response> {
    s.set_write_timeout(Some(Duration::from_secs(8))).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(90))).ok()?;
    let result = request.write_to(s);
    if let Request::PostAuthMessageResponse {
        response: Some(text),
    } = &mut request
    {
        text.zeroize();
    }
    result.ok()?;
    Response::read_from(s).ok()
}

#[test]
fn system_session() {
    let found = sessions();
    assert_eq!(found[0].name, "COSMIC");
    assert_eq!(found[0].cmd.last().unwrap(), "start-cosmic");
    assert!(
        found[0]
            .env
            .contains(&"XDG_SESSION_TYPE=wayland".to_string())
    );
}
