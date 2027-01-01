// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    Msg,
    control::{Result, Tx, art, panel},
};
use cosmic::{
    Element,
    iced::{Alignment, Length, futures::StreamExt},
    widget::{self as w, button, text},
};
use nmrs::{
    AccessPoint, ActiveConnection as Link, ActiveConnectionState as State, ConnectType,
    ConnectivityState, EapOptions, NetworkEvent, NetworkManager, NetworkSnapshot, WifiSecurity,
    agent::{
        SecretAgent, SecretAgentCapabilities, SecretAgentFlags, SecretResponder, SecretSetting,
    },
};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc;

#[derive(Clone)]
pub enum Event {
    Snapshot(Arc<NetworkSnapshot>),
    Ready(mpsc::Sender<Request>),
    Finished(bool),
    Airplane(bool),
    Wireless(bool),
    Disconnect(String),
    Vpn(String),
    Select(Arc<AccessPoint>, Option<String>),
    Ask(String, bool),
    Identity(String),
    Password(String),
    Reveal,
    Connect,
    Cancel,
    Scan,
}
// Messages may carry input. Do not include their contents in widget traces.
impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NetworkEvent")
    }
}
pub enum Action {
    Wireless(bool),
    Airplane(bool),
    Disconnect(String),
    Vpn(String),
    Saved(String, String),
    Join(Arc<AccessPoint>, WifiSecurity),
}
pub enum Request {
    Scan,
    Do(Action),
    Reply(Option<(String, String)>),
}
enum Prompt {
    Join(Arc<AccessPoint>),
    Agent(String, bool),
}
#[derive(Default)]
pub struct View {
    current: Option<Arc<NetworkSnapshot>>,
    send: Option<mpsc::Sender<Request>>,
    busy: bool,
    prompt: Option<Prompt>,
    id: String,
    password: String,
    reveal: bool,
}

fn wifi(strength: u8) -> &'static str {
    match strength {
        0..=24 => "network-wireless-signal-weak-symbolic",
        25..=49 => "network-wireless-signal-ok-symbolic",
        50..=74 => "network-wireless-signal-good-symbolic",
        _ => "network-wireless-signal-excellent-symbolic",
    }
}
fn icon(links: &[Link], state: ConnectivityState) -> &'static str {
    if links.iter().any(|l| matches!(l, Link::Vpn(_))) {
        return "network-vpn-symbolic";
    }
    if links.iter().any(|l| matches!(l, Link::Wired(_))) {
        return match state {
            ConnectivityState::Full => "network-wired-symbolic",
            ConnectivityState::Limited | ConnectivityState::Portal => {
                "network-wired-acquiring-symbolic"
            }
            _ => "network-wired-disconnected-symbolic",
        };
    }
    for l in links {
        if let Link::Wifi(ap) = l {
            return if ap.state == State::Activating {
                "network-wireless-acquiring-symbolic"
            } else {
                wifi(ap.strength.unwrap_or_default())
            };
        }
    }
    "network-wired-disconnected-symbolic"
}
fn credentials(mode: ConnectType, identity: String, password: String) -> WifiSecurity {
    match mode {
        ConnectType::Eap => WifiSecurity::WpaEap {
            opts: EapOptions::new(identity, password),
        },
        ConnectType::Sae => WifiSecurity::Sae { psk: password },
        ConnectType::Psk => WifiSecurity::WpaPsk { psk: password },
        _ => WifiSecurity::Open,
    }
}
async fn apply(nm: NetworkManager, action: Action) -> nmrs::Result<()> {
    match action {
        Action::Wireless(on) => nm.set_wireless_enabled(on).await,
        Action::Airplane(on) => nm.set_airplane_mode(on).await,
        Action::Disconnect(id) => nm.disconnect_by_uuid(&id).await,
        Action::Saved(id, iface) => {
            nm.connect_by_uuid(
                &id,
                nmrs::ConnectByUuidConfig::default().with_interface(&iface),
            )
            .await
        }
        Action::Vpn(id) => nm.connect_by_uuid(&id, Default::default()).await,
        Action::Join(ap, auth) => {
            nm.connect_to_bssid(&ap.ssid, Some(&ap.bssid), Some(&ap.interface), auth)
                .await
        }
    }
}
struct Challenge {
    responder: SecretResponder,
    setting: SecretSetting,
    hints: Vec<String>,
}
impl Challenge {
    async fn reply(self, input: Option<(String, String)>) -> nmrs::Result<()> {
        let r = self.responder;
        let Some((id, password)) = input else {
            return r.cancel().await;
        };
        match self.setting {
            SecretSetting::WifiEap { .. } => {
                r.wifi_eap((!id.is_empty()).then_some(id), password).await
            }
            SecretSetting::WifiPsk { .. } => r.wifi_psk(password).await,
            SecretSetting::Vpn { .. } => {
                let keys = if self.hints.is_empty() {
                    vec!["password".to_string()]
                } else {
                    self.hints
                };
                r.vpn_secrets(
                    keys.into_iter()
                        .map(|key| (key, password.clone()))
                        .collect(),
                )
                .await
            }
            _ => r.no_secrets().await,
        }
    }
}

fn event(e: Event) -> Msg {
    Msg::Network(e)
}
async fn session(tx: Tx, client: NetworkManager) -> Result<()> {
    let mut events = client.network_events().await?;
    let (sender, mut rx) = mpsc::channel(12);
    let mut operation = tokio::task::JoinSet::new();
    let mut agent: Option<(
        nmrs::agent::SecretAgentHandle,
        cosmic::iced::futures::channel::mpsc::Receiver<nmrs::agent::SecretRequest>,
    )> = None;
    let mut challenge: Option<Challenge> = None;
    let mut pending = None;
    tx.unbounded_send(event(Event::Ready(sender)))?;
    let mut refresh = true;
    let mut scan_due = None;
    let mut scanning = tokio::task::JoinSet::new();
    loop {
        if refresh {
            tx.unbounded_send(event(Event::Snapshot(Arc::new(client.snapshot().await?))))?;
            refresh = false;
            scan_due = None;
        }
        tokio::select! {
            ev=events.next()=>match ev.ok_or("events closed")??{
                NetworkEvent::AccessPointsChanged=>{scan_due.get_or_insert_with(||tokio::time::Instant::now()+Duration::from_millis(350));},
                NetworkEvent::NetworkManagerRestarted=>return Err("reconnect".into()),
                _=>refresh=true
            },
            ()=async{if let Some(due)=scan_due{tokio::time::sleep_until(due).await}},if scan_due.is_some()=>refresh=true,
            request=rx.recv()=>match request{
                None=>return Ok(()),
                Some(Request::Scan)=>{
                    refresh=true;
                    if scanning.is_empty() {
                        let nm = client.clone();
                        scanning.spawn(async move { let _ = nm.scan_networks(None).await; });
                    }
                },
                Some(Request::Do(a))=>{
                    // A cancel click must reach NetworkManager even during authentication.
                    if !operation.is_empty() {
                        if !matches!(a, Action::Disconnect(_)) { continue; }
                        if let Some(c) = challenge.take() { let _ = c.reply(None).await; }
                        operation.shutdown().await;
                        if let Some((handle, _)) = agent.take() { let _ = handle.unregister().await; }
                    }
                    pending=match &a{Action::Saved(id,_)|Action::Vpn(id)=>Some(id.clone()),_=>None};
                    if pending.is_some(){
                        agent=SecretAgent::builder()
                            .with_identifier("local.cosmic.ShellKit.Network")
                            .with_capabilities(SecretAgentCapabilities::VPN_HINTS).register().await.ok();
                    }
                    let nm = client.clone();
                    operation.spawn(async move {
                        matches!(tokio::time::timeout(Duration::from_secs(100), apply(nm, a)).await, Ok(Ok(())))
                    });
                },
                Some(Request::Reply(value))=>if let Some(c)=challenge.take(){let _=c.reply(value).await;},
            },
            prompt=async{
                let (handle,requests)=agent.as_mut().unwrap();
                tokio::select!{r=requests.next()=>r.ok_or("agent closed").map(Some),c=handle.cancellations().next()=>c.ok_or("agent closed").map(|_|None)}
            },if agent.is_some()=>match prompt?{
                Some(req) if pending.as_ref()==Some(&req.connection_uuid)
                    && req.flags.contains(SecretAgentFlags::ALLOW_INTERACTION)
                    && matches!(req.setting,SecretSetting::WifiEap{..}|SecretSetting::WifiPsk{..}|SecretSetting::Vpn{..})=>{
                    let eap=matches!(req.setting,SecretSetting::WifiEap{..});
                    challenge=Some(Challenge{responder:req.responder,setting:req.setting,hints:req.hints});
                    tx.unbounded_send(event(Event::Ask(req.connection_id,eap)))?;
                }
                Some(req)=>{let _=req.responder.no_secrets().await;}
                None=>{if challenge.take().is_some(){tx.unbounded_send(event(Event::Cancel))?;}}
            },
            Some(_)=scanning.join_next(), if !scanning.is_empty()=>refresh=true,
            Some(result)=operation.join_next(), if !operation.is_empty()=>{
                let ok = result.unwrap_or(false);
                pending=None;challenge=None;refresh=true;
                if let Some((handle,_))=agent.take(){let _=handle.unregister().await;}
                tx.unbounded_send(event(Event::Finished(ok)))?;
            }
        }
    }
}
pub async fn run(tx: Tx) -> Result<()> {
    session(tx, NetworkManager::new().await?).await
}
impl View {
    pub fn icon(&self) -> &'static str {
        self.current
            .as_ref()
            .map_or("network-wired-disconnected-symbolic", |s| {
                icon(&s.active_connections, s.connectivity.state)
            })
    }
    fn send(&self, r: Request) -> bool {
        self.send.as_ref().is_some_and(|tx| tx.try_send(r).is_ok())
    }
    pub fn scan(&self) {
        if self.current.as_ref().is_some_and(|s| s.wifi.enabled) {
            self.send(Request::Scan);
        }
    }
    pub fn close(&mut self) {
        if matches!(self.prompt.take(), Some(Prompt::Agent(..))) {
            self.send(Request::Reply(None));
        }
        self.id.clear();
        self.password.clear();
        self.reveal = false;
    }
    pub fn update(&mut self, e: Event, error: &mut Option<&'static str>) {
        use Event::*;
        let action = match e {
            Snapshot(s) => {
                self.current = Some(s);
                return;
            }
            Ready(tx) => {
                self.close();
                self.busy = false;
                self.send = Some(tx);
                *error = None;
                return;
            }
            Finished(ok) => {
                self.prompt = None;
                self.close();
                self.busy = false;
                *error = (!ok).then_some("操作未完成，请检查网络或认证信息");
                return;
            }
            Scan => {
                self.scan();
                return;
            }
            Identity(v) => {
                self.id = v;
                return;
            }
            Password(v) => {
                self.password = v;
                return;
            }
            Reveal => {
                self.reveal = !self.reveal;
                return;
            }
            Cancel => {
                self.close();
                return;
            }
            Ask(name, eap) => {
                self.prompt = Some(Prompt::Agent(name, eap));
                return;
            }
            Connect => {
                let id = std::mem::take(&mut self.id);
                let password = std::mem::take(&mut self.password);
                self.reveal = false;
                match self.prompt.take() {
                    Some(Prompt::Join(ap)) => Action::Join(
                        ap.clone(),
                        credentials(ap.security.preferred_connect_type(), id, password),
                    ),
                    Some(Prompt::Agent(..)) => {
                        self.send(Request::Reply(Some((id, password))));
                        return;
                    }
                    None => return,
                }
            }
            Disconnect(id) => Action::Disconnect(id),
            _ if self.busy => return,
            Airplane(v) => Action::Airplane(v),
            Wireless(v) => Action::Wireless(v),
            Vpn(id) => Action::Vpn(id),
            Select(ap, Some(uuid)) => Action::Saved(uuid, ap.interface.clone()),
            Select(ap, None) => {
                let mode = ap.security.preferred_connect_type();
                if ap.security.wep40 || ap.security.wep104 || matches!(mode, ConnectType::Owe) {
                    *error = Some("请在网络设置中配置该加密网络");
                    return;
                } else if matches!(mode, ConnectType::Open) {
                    Action::Join(ap, WifiSecurity::Open)
                } else {
                    *error = None;
                    self.prompt = Some(Prompt::Join(ap));
                    return;
                }
            }
        };
        self.busy = self.send(Request::Do(action));
        *error = (!self.busy).then_some("网络服务暂不可用");
    }
}
fn toggle(label: &'static str, value: bool, msg: fn(bool) -> Event) -> Element<'static, Msg> {
    w::toggler(value)
        .label(label.to_owned())
        .width(Length::Fill)
        .spacing(12)
        .on_toggle(move |on| event(msg(on)))
        .into()
}
impl View {
    pub fn content(
        &self,
        error: Option<&'static str>,
        scroll: &crate::popup::Scroll,
    ) -> Element<'_, Msg> {
        use Event::*;
        let mut page = panel("网络", error);
        let settings = button::text("网络设置…").on_press(Msg::Settings);
        let Some(s) = &self.current else {
            return page.push(text("正在读取网络状态…")).push(settings).into();
        };
        if let Some(prompt) = &self.prompt {
            let (name, eap, wps) = match prompt {
                Prompt::Join(ap) => (
                    ap.ssid.as_str(),
                    ap.security.is_enterprise(),
                    ap.security.wps,
                ),
                Prompt::Agent(name, eap) => (name.as_str(), *eap, false),
            };
            page = page.push(text::heading(name));
            if eap {
                page = page
                    .push(w::text_input("身份", self.id.as_str()).on_input(|v| event(Identity(v))))
            }
            return page
                .push(
                    w::secure_input(
                        "密码或密钥",
                        self.password.as_str(),
                        Some(event(Reveal)),
                        !self.reveal,
                    )
                    .on_input(|v| event(Password(v)))
                    .on_submit(|_| event(Connect)),
                )
                .push_maybe(wps.then(|| text::caption("也可以使用路由器上的 WPS 按钮")))
                .push(
                    w::row([])
                        .spacing(12)
                        .push(w::space::horizontal())
                        .push(button::standard("取消").on_press(event(Cancel)))
                        .push(button::suggested("连接").on_press(event(Connect))),
                )
                .push(settings)
                .into();
        }
        let airplane = s.airplane_mode.is_airplane_mode();
        page = page.push(toggle("飞行模式", airplane, Airplane));
        if !airplane && s.wifi.present {
            page = page.push(toggle("Wi-Fi", s.wifi.enabled, Wireless));
        }
        if self.busy {
            page = page.push(text::caption("正在处理连接…"))
        }
        let mut list = w::column([])
            .width(Length::Fill)
            .spacing(8)
            .padding(cosmic::iced::Padding::ZERO.right(8));
        for link in &s.active_connections {
            let (name, id, ip, symbol, detail, state) = match link {
                Link::Wifi(v) => (
                    &v.ssid,
                    &v.uuid,
                    &v.ip4_address,
                    wifi(v.strength.unwrap_or(0)),
                    v.bssid.clone(),
                    v.state,
                ),
                Link::Wired(v) => (
                    &v.id,
                    &v.uuid,
                    &v.ip4_address,
                    "network-wired-symbolic",
                    v.speed_mbps.map(|n| format!("{n} Mbps")),
                    v.state,
                ),
                Link::Vpn(v) => (
                    &v.id,
                    &v.uuid,
                    &v.ip4_address,
                    "network-vpn-symbolic",
                    None,
                    v.state,
                ),
                _ => continue,
            };
            let sub = ip
                .iter()
                .chain(detail.iter())
                .cloned()
                .collect::<Vec<_>>()
                .join("  ·  ");
            list = list.push(
                w::row([])
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(w::icon(art(symbol)).size(20))
                    .push(
                        w::column([])
                            .width(Length::Fill)
                            .push(text::body(name.as_str()))
                            .push(text::caption(sub)),
                    )
                    .push(
                        button::text(if state == State::Activated {
                            "断开"
                        } else {
                            "取消"
                        })
                        .on_press(event(Disconnect(id.clone()))),
                    ),
            );
        }
        if !s.saved_vpn_profiles.is_empty() {
            list = list.push(text::heading("VPN 连接"))
        }
        for vpn in &s.saved_vpn_profiles {
            if !s
                .active_connections
                .iter()
                .any(|l| matches!(l,Link::Vpn(active) if active.uuid==vpn.uuid))
            {
                list = list.push(
                    button::text(vpn.id.as_str())
                        .width(Length::Fill)
                        .on_press(event(Vpn(vpn.uuid.clone()))),
                )
            }
        }
        if s.wifi.enabled && !airplane {
            list = list.push(
                w::row([])
                    .align_y(Alignment::Center)
                    .push(text::heading("可见的无线网络").width(Length::Fill))
                    .push(
                        button::icon(w::icon::from_name("view-refresh-symbolic"))
                            .on_press(event(Scan)),
                    ),
            );
            for group in s.wifi_groups().into_iter().filter(|g| !g.active) {
                let ap = group.strongest;
                let uuid = group.saved_profiles.first().map(|v| v.uuid.clone());
                let row = w::row([])
                    .width(Length::Fill)
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .push(w::icon(art(wifi(ap.strength))).size(18))
                    .push(text::body(group.ssid).width(Length::Fill))
                    .push_maybe(uuid.is_some().then(|| text::caption("已保存")))
                    .push_maybe(
                        ap.security
                            .privacy
                            .then(|| w::icon::from_name("system-lock-screen-symbolic").size(16)),
                    );
                let ap = Arc::new(ap);
                let mut item = w::column([]).width(Length::Fill).push(
                    button::custom(row)
                        .width(Length::Fill)
                        .padding([9, 12])
                        .on_press(event(Select(ap.clone(), uuid.clone()))),
                );
                if error.is_some() && uuid.is_some() {
                    item =
                        item.push(button::text("重新输入密码").on_press(event(Select(ap, None))));
                }
                list = list.push(item);
            }
        }
        page.push(w::divider::horizontal::light())
            .push(scroll.list(0, list, Length::Fill))
            .push(settings)
            .height(488)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signal_levels() {
        for (v, n) in [
            (0, "weak"),
            (24, "weak"),
            (25, "ok"),
            (50, "good"),
            (75, "excellent"),
            (100, "excellent"),
        ] {
            assert_eq!(wifi(v), format!("network-wireless-signal-{n}-symbolic"))
        }
        assert_eq!(
            icon(&[], ConnectivityState::Full),
            "network-wired-disconnected-symbolic"
        );
    }
    #[test]
    fn cancel_during_connection() {
        let mut v = View::default();
        let (tx, mut rx) = mpsc::channel(2);
        let mut error = None;
        v.update(Event::Ready(tx), &mut error);
        v.update(Event::Vpn("test".into()), &mut error);
        assert!(v.busy);
        v.update(Event::Disconnect("test".into()), &mut error);
        assert!(matches!(rx.try_recv(), Ok(Request::Do(Action::Vpn(_)))));
        assert!(matches!(
            rx.try_recv(),
            Ok(Request::Do(Action::Disconnect(_)))
        ));
    }
    #[test]
    fn secret_lifetime() {
        let mut v = View::default();
        let mut error = None;
        v.update(Event::Ask("test".into(), true), &mut error);
        let e = Event::Password("private".into());
        assert!(!format!("{e:?}").contains("private"));
        v.update(e, &mut error);
        v.close();
        assert!(v.password.is_empty() && v.prompt.is_none());
    }
}

#[tokio::test]
#[ignore = "reads the host NetworkManager without logging connection details"]
async fn host_read() {
    let nm = NetworkManager::new().await.unwrap();
    let _events = nm.network_events().await.unwrap();
    let s = nm.snapshot().await.unwrap();
    assert!(s.wifi.present || !s.wired_devices.is_empty());
    assert!(icon(&s.active_connections, s.connectivity.state).ends_with("-symbolic"));
    let _ = s.wifi_groups();
}
