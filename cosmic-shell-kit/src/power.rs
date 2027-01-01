// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    App, Msg,
    control::{self, Result, Tx, art},
};
use cosmic::{
    Element,
    cosmic_config::{Config, ConfigGet},
    iced::{Alignment, Length, futures::StreamExt},
    widget::{self as w, button, text},
};
use zbus::{Connection, MatchRule, MessageStream, Proxy};

const UP: &str = "org.freedesktop.UPower";
const DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const KB: &str = "/org/freedesktop/UPower/KbdBacklight";
const COSMIC: &str = "com.system76.CosmicSettingsDaemon";
const SCREEN: &str = "/com/system76/CosmicSettingsDaemon";
const DAEMON: &str = "com.system76.PowerDaemon";
const PD: &str = "/com/system76/PowerDaemon";
const PROFILE: &str = "net.hadess.PowerProfiles";
const PP: &str = "/net/hadess/PowerProfiles";
const SHOW: &str = "show_percentage";

#[derive(Default, Clone, Debug)]
pub struct Power {
    present: bool,
    percent: f64,
    state: u32,
    battery: bool,
    seconds: i64,
    profile: String,
    limit: Option<bool>,
    levels: [Option<(i32, i32)>; 2],
}
#[derive(Clone, Debug)]
pub enum Action {
    Profile(&'static str),
    Limit(bool),
    Slide(usize, i32),
    Commit(usize),
    Show(bool),
}
#[derive(Default)]
pub struct View {
    pub data: Power,
    pub show: bool,
    drag: [Option<i32>; 2],
}
impl Power {
    pub fn icon(&self) -> String {
        if !self.present {
            if let Some((v, max)) = self.levels[0] {
                let level = match v * 100 / max {
                    0 => "off",
                    1..=33 => "low",
                    34..=66 => "medium",
                    _ => "high",
                };
                return format!("cosmic-applet-battery-display-brightness-{level}-symbolic");
            }
            return if self.levels[1].is_some() {
                "keyboard-brightness-symbolic"
            } else {
                "plugged-into-power-symbolic"
            }
            .into();
        }
        let limited = self.limit == Some(true);
        let n = [
            (95., 100),
            (80., 90),
            (65., 80),
            (35., 50),
            (20., 35),
            (14., 20),
            (9., 10),
            (5., 5),
        ]
        .into_iter()
        .find(|(edge, level)| self.percent > *edge && (!limited || *level <= 80))
        .map_or(0, |(_, n)| n);
        let flag = if limited { "limited-" } else { "" };
        let bolt = if self.state == 1 && !self.battery {
            "charging-"
        } else {
            ""
        };
        format!("cosmic-applet-battery-level-{n}-{flag}{bolt}symbolic")
    }
    fn summary(&self) -> String {
        if !self.present {
            return "外接电源".into();
        }
        let label = match self.state {
            1 if !self.battery => "正在充电",
            2 => "剩余时间",
            4 => "已充满",
            5 => "等待充电",
            _ if self.battery => "使用电池",
            _ => "已接通电源",
        };
        let mut s = format!("{:.0}%  ·  {label}", self.percent);
        if self.seconds > 0 && matches!(self.state, 1 | 2) {
            let m = (self.seconds + 59) / 60;
            s += &format!("  {} 小时 {} 分钟", m / 60, m % 60);
        }
        s
    }
}
struct Bus<'a> {
    up: Proxy<'a>,
    dev: Proxy<'a>,
    kbd: Proxy<'a>,
    screen: Proxy<'a>,
    pd: Proxy<'a>,
    pp: Proxy<'a>,
}
impl Bus<'_> {
    async fn read(&self) -> Result<Power> {
        let dev = &self.dev;
        let present = dev.get_property("IsPresent").await?;
        let state = dev.get_property("State").await?;
        let percent: f64 = dev.get_property("Percentage").await?;
        let battery = self.up.get_property("OnBattery").await?;
        let seconds = dev
            .get_property(if state == 1 {
                "TimeToFull"
            } else {
                "TimeToEmpty"
            })
            .await
            .unwrap_or(0);
        let profile = self
            .pp
            .get_property("ActiveProfile")
            .await
            .unwrap_or_default();
        let limit = self
            .pd
            .call::<_, _, (u8, u8)>("GetChargeThresholds", &())
            .await
            .ok()
            .map(|(a, b)| a < b && b < 100);
        let screen = self
            .screen
            .get_property::<i32>("DisplayBrightness")
            .await
            .ok()
            .zip(self.screen.get_property("MaxDisplayBrightness").await.ok());
        let kbd = self
            .kbd
            .call::<_, _, i32>("GetBrightness", &())
            .await
            .ok()
            .zip(self.kbd.call("GetMaxBrightness", &()).await.ok());
        Ok(Power {
            present,
            state,
            percent: percent.clamp(0., 100.),
            battery,
            seconds,
            profile,
            limit,
            levels: [screen, kbd].map(|l| l.filter(|&(v, m)| v >= 0 && m > 0)),
        })
    }
    async fn set(&self, action: Action) -> Result<()> {
        match action {
            Action::Profile(s) => self.pp.set_property("ActiveProfile", s).await?,
            Action::Limit(on) => {
                let pair: (u8, u8) = if on { (70, 80) } else { (90, 100) };
                self.pd
                    .call::<_, _, ()>("SetChargeThresholds", &(pair,))
                    .await?;
            }
            Action::Slide(0, v) => self.screen.set_property("DisplayBrightness", v).await?,
            Action::Slide(1, v) => self.kbd.call::<_, _, ()>("SetBrightness", &(v,)).await?,
            _ => (),
        }
        Ok(())
    }
}
async fn signals(c: &Connection, path: &'static str) -> Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(path)?
        .build();
    Ok(MessageStream::for_match_rule(rule, c, Some(16)).await?)
}
pub async fn run(tx: Tx) -> Result<()> {
    let sys = Connection::system().await?;
    let user = Connection::session().await?;
    let b = Bus {
        dev: Proxy::new(&sys, UP, DEVICE, "org.freedesktop.UPower.Device").await?,
        up: Proxy::new(&sys, UP, "/org/freedesktop/UPower", UP).await?,
        kbd: Proxy::new(&sys, UP, KB, "org.freedesktop.UPower.KbdBacklight").await?,
        screen: Proxy::new(&user, COSMIC, SCREEN, COSMIC).await?,
        pd: Proxy::new(&sys, DAEMON, PD, DAEMON).await?,
        pp: Proxy::new(&sys, PROFILE, PP, PROFILE).await?,
    };
    let mut streams = cosmic::iced::futures::stream::SelectAll::new();
    for path in [DEVICE, "/org/freedesktop/UPower", KB, PP, PD] {
        streams.push(signals(&sys, path).await?);
    }
    streams.push(signals(&user, SCREEN).await?);
    let (send, mut rx) = tokio::sync::mpsc::channel(8);
    tx.unbounded_send(Msg::PowerReady(send))?;
    let _watch = Config::new("com.system76.CosmicAppletBattery", 1)
        .ok()
        .and_then(|c| {
            let tx = tx.clone();
            let read = move |c: &Config| {
                let _ =
                    tx.unbounded_send(Msg::PowerAction(Action::Show(c.get(SHOW).unwrap_or(false))));
            };
            read(&c);
            c.watch(move |c, _| read(&c)).ok()
        });
    loop {
        tx.unbounded_send(Msg::Battery(b.read().await?))?;
        tokio::select! {
            m=rx.recv()=>match m{
                Some(Some(cmd))=>tx.unbounded_send(Msg::Failure(b.set(cmd).await.err().map(|_|"更改失败，请检查设备支持及权限")))?,
                Some(None)=>(),
                None=>return Ok(())
            },
            e=streams.next()=>{e.ok_or("signal stream closed")??;},
        }
    }
}
impl App {
    pub fn power_action(&mut self, a: Action) {
        match a {
            Action::Show(on) => self.power.show = on,
            Action::Slide(i, v) => self.power.drag[i] = Some(v),
            a => {
                let cmd = if let Action::Commit(i) = a {
                    let Some(v) = self.power.drag[i].take() else {
                        return;
                    };
                    Action::Slide(i, v)
                } else {
                    a
                };
                if !self
                    .power_tx
                    .as_ref()
                    .is_some_and(|tx| tx.try_send(Some(cmd)).is_ok())
                {
                    self.error = Some("电源服务暂不可用");
                }
            }
        }
    }
    pub fn battery_content(&self) -> Element<'_, Msg> {
        let p = &self.power.data;
        let mut panel = control::panel("电源与电池", self.error).push(text::body(p.summary()));
        if !p.profile.is_empty() {
            let mut profiles = w::row([]).width(Length::Fill).spacing(8);
            for (id, name) in [
                ("power-saver", "节能"),
                ("balanced", "平衡"),
                ("performance", "高性能"),
            ] {
                let class = if id == p.profile {
                    cosmic::theme::Button::Suggested
                } else {
                    cosmic::theme::Button::Standard
                };
                profiles = profiles.push(
                    button::custom(
                        text::body(name)
                            .width(Length::Fill)
                            .align_x(Alignment::Center),
                    )
                    .class(class)
                    .padding([8, 4])
                    .width(Length::FillPortion(1))
                    .on_press(Msg::PowerAction(Action::Profile(id))),
                );
            }
            panel = panel.push(profiles);
        }
        if let Some(on) = p.limit {
            panel = panel.push(
                w::toggler(on)
                    .width(Length::Fill)
                    .spacing(12)
                    .label("充电上限 80%".to_string())
                    .on_toggle(|v| Msg::PowerAction(Action::Limit(v))),
            );
        }
        for (i, level) in p.levels.iter().enumerate() {
            if let Some((v, m)) = *level {
                let v = self.power.drag[i].unwrap_or(v).clamp(0, m);
                let symbol = if i == 0 {
                    "cosmic-applet-battery-display-brightness-high-symbolic"
                } else {
                    "keyboard-brightness-symbolic"
                };
                panel = panel.push(
                    w::row([])
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .push(w::icon(art(symbol)).size(18))
                        .push(
                            w::slider(0..=m, v, move |v| Msg::PowerAction(Action::Slide(i, v)))
                                .on_release(Msg::PowerAction(Action::Commit(i))),
                        )
                        .push(text::body(format!("{:.0}%", 100. * v as f64 / m as f64)).width(48)),
                );
            }
        }
        panel
            .push(w::divider::horizontal::light())
            .push(button::text("电源与电池设置…").on_press(Msg::Settings))
            .into()
    }
    pub fn percent(&self) -> Option<String> {
        (self.power.show && self.power.data.present)
            .then(|| format!("{:.0}%", self.power.data.percent))
    }
    pub fn end_drag(&mut self) {
        self.power.drag = [None; 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ac_is_not_charging() {
        let mut p = Power {
            present: true,
            percent: 100.,
            state: 4,
            ..Default::default()
        };
        assert!(p.icon().ends_with("100-symbolic"));
        p.state = 1;
        assert!(p.icon().ends_with("100-charging-symbolic"));
        p.battery = true;
        p.limit = Some(true);
        assert!(p.icon().ends_with("80-limited-symbolic"));
        for (pct, n) in [
            (0, 0),
            (6, 5),
            (10, 10),
            (15, 20),
            (21, 35),
            (36, 50),
            (66, 80),
            (81, 90),
            (96, 100),
        ] {
            p.limit = None;
            p.percent = pct as f64;
            assert!(p.icon().ends_with(&format!("-{n}-symbolic")));
        }
    }
}

#[tokio::test]
#[ignore = "requires UPower and a running COSMIC session"]
async fn host_read() {
    let (tx, mut rx) = cosmic::iced::futures::channel::mpsc::unbounded();
    let session = run(tx);
    tokio::select! {
        result=session=>panic!("Power service ended: {result:?}"),
        _=tokio::time::sleep(std::time::Duration::from_secs(8))=>panic!("no response"),
        _=async{
            let mut _commands=None;
            while let Some(m)=rx.next().await{
                if let Msg::PowerReady(tx)=m{_commands=Some(tx);continue;}
                if let Msg::Battery(p)=m{
                    assert!(p.present);
                    assert!(!p.profile.is_empty());
                    assert!(p.levels[0].is_some());
                    assert!((0.0..=100.0).contains(&p.percent));
                    return
                }
            }
            panic!("no power state");
        }=>()
    }
}
