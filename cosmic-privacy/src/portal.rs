// Only accept successful Portal responses correlated with a backend request.
// The backend receives the final request path even without a handle_token.
use crate::model::*;
use serde_json::Value;
use std::{collections::HashMap, path::Path, process::Command};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub fn monitor() -> Command {
    let mut cmd = Command::new("/usr/bin/busctl");
    cmd.args(["--user", "monitor", "--json=short"]);
    for (interface, method) in [
        ("Screenshot", "Screenshot"),
        ("ScreenCast", "Start"),
        ("RemoteDesktop", "Start"),
    ] {
        cmd.arg(format!("--match=type='method_call',sender='{PORTAL}',interface='org.freedesktop.impl.portal.{interface}',member='{method}'"));
    }
    for (interface, method) in [("Request", "Response"), ("Session", "Closed")] {
        cmd.arg(format!("--match=type='signal',sender='{PORTAL}',interface='org.freedesktop.portal.{interface}',member='{method}'"));
    }
    cmd.arg("--match=type='method_call',destination='org.freedesktop.portal.Desktop',interface='org.freedesktop.portal.Session',member='Close'");
    cmd
}
fn owner(request: &str) -> Option<String> {
    let who = request
        .strip_prefix("/org/freedesktop/portal/desktop/request/")?
        .split('/')
        .next()?;
    who.bytes()
        .all(|b| b.is_ascii_digit() || b == b'_')
        .then(|| format!(":{}", who.replace('_', ".")))
}
fn pid(who: &str) -> Option<u32> {
    let data = Command::new("/usr/bin/busctl")
        .args([
            "--user",
            "--timeout=1",
            "call",
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            "s",
            who,
        ])
        .output()
        .ok()?;
    String::from_utf8(data.stdout)
        .ok()?
        .strip_prefix("u ")?
        .trim()
        .parse()
        .ok()
}
struct Pending {
    session: String,
    item: Item,
    owner: String,
}
#[derive(Default)]
pub struct Portal {
    pending: HashMap<String, Pending>,
    sessions: HashMap<String, (String, Item)>,
}
impl Portal {
    pub fn items(&mut self) -> Vec<Item> {
        self.sessions
            .retain(|_, (_, i)| i.pid == 0 || Path::new(&format!("/proc/{}", i.pid)).exists());
        self.sessions.values().map(|(_, i)| i.clone()).collect()
    }
    pub fn process(&mut self, v: &Value) -> Option<Item> {
        let data = &v["payload"]["data"];
        let path = v["path"].as_str()?;
        match (v["interface"].as_str()?, v["member"].as_str()?) {
            ("org.freedesktop.portal.Session", "Closed") => {
                self.sessions.remove(path);
                self.sessions.remove(&format!("{path}:screen"));
            }
            ("org.freedesktop.portal.Session", "Close") => {
                if self
                    .sessions
                    .get(path)
                    .or_else(|| self.sessions.get(&format!("{path}:screen")))
                    .is_some_and(|(who, _)| v["sender"] == *who)
                {
                    self.sessions.remove(path);
                    self.sessions.remove(&format!("{path}:screen"));
                }
            }
            ("org.freedesktop.portal.Request", "Response") => {
                let mut req = self.pending.remove(path)?;
                if data[0] != 0 {
                    return None;
                }
                req.item.since = now();
                if req.item.kind == Kind::Shot {
                    return Some(req.item);
                }
                if req.item.kind == Kind::Control {
                    if data[1]["streams"]["data"]
                        .as_array()
                        .is_some_and(|s| !s.is_empty())
                    {
                        let mut screen = req.item.clone();
                        screen.kind = Kind::Screen;
                        self.sessions.insert(
                            format!("{}:screen", req.session),
                            (req.owner.clone(), screen),
                        );
                    }
                    if data[1]["devices"]["data"] == 0 {
                        return None;
                    }
                }
                self.sessions.insert(req.session, (req.owner, req.item));
            }
            (interface, method) => {
                let kind = match (interface, method) {
                    ("org.freedesktop.impl.portal.Screenshot", "Screenshot") => Kind::Shot,
                    ("org.freedesktop.impl.portal.ScreenCast", "Start") => Kind::Screen,
                    ("org.freedesktop.impl.portal.RemoteDesktop", "Start") => Kind::Control,
                    _ => return None,
                };
                let key = data[0].as_str()?;
                let who = owner(key)?;
                let (session, app) = if kind == Kind::Shot {
                    ("", data[1].as_str()?)
                } else {
                    (data[1].as_str()?, data[2].as_str()?)
                };
                let pid = pid(&who).unwrap_or(0);
                let app = if app.is_empty() {
                    executable(pid).unwrap_or_default()
                } else {
                    app.to_owned()
                };
                self.pending
                    .retain(|_, p| now().saturating_sub(p.item.since) < 600);
                if self.pending.len() < 128 {
                    self.pending.insert(
                        key.into(),
                        Pending {
                            session: session.into(),
                            item: Item::new(kind, &app, pid, "Portal"),
                            owner: who,
                        },
                    );
                }
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_successful_request_and_close() {
        let mut p = Portal::default();
        let result = |code| json!({"path":"handle","interface":"org.freedesktop.portal.Request","member":"Response","payload":{"data":[code,{"devices":{"data":3},"streams":{"data":[1]}}]}});
        for (kind, code) in [(Kind::Shot, 1), (Kind::Shot, 0), (Kind::Control, 0)] {
            p.pending.insert(
                "handle".into(),
                Pending {
                    session: "/session".into(),
                    owner: ":1.10".into(),
                    item: Item::new(kind, "Demo", 0, "Portal"),
                },
            );
            let event = p.process(&result(code));
            assert_eq!(event.is_some(), kind == Kind::Shot && code == 0);
        }
        assert_eq!(p.items().len(), 2);
        p.process(&json!({"path":"/session","interface":"org.freedesktop.portal.Session","member":"Closed"}));
        assert!(p.items().is_empty());
        assert_eq!(
            owner("/org/freedesktop/portal/desktop/request/1_25/test").unwrap(),
            ":1.25"
        );
    }
}
