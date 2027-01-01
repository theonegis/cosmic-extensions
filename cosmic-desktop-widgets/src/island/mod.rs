mod clips;
mod data;
mod view;
use crate::{App, Msg, Pos};
use chrono::{Local, Timelike};
use cosmic::{
    app::Task,
    iced::{
        self, Subscription,
        platform_specific::shell::commands::layer_surface::{set_margin, set_size},
    },
};
use std::time::{Duration, Instant};
pub use view::card;

pub const INDEX: usize = 4; // Stable slot in layout.json and visible.json
pub const SMALL: (i32, i32) = (276, 56);
const LARGE: (i32, i32) = (440, 354);
pub const RADIUS: u32 = 28;
#[derive(Default, Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Tab {
    #[default]
    Device,
    Media,
    Clips,
    Apps,
}
#[derive(Clone, Debug)]
pub enum Action {
    Toggle,
    Choose(Tab),
    Frame,
    Minute,
    Equipment(Option<String>, Option<[u64; 2]>),
    Ranking(data::Top),
    Players(Vec<data::Media>),
    NextPlayer,
    Control(usize),
    Record,
    Captured(clips::Clip),
    Copy(usize),
    Clear,
    Unavailable,
    Feedback(&'static str),
}
#[derive(Default)]
struct Motion {
    from: f32,
    value: f32,
    target: f32,
    start: Option<Instant>,
}
impl Motion {
    fn aim(&mut self, to: f32) {
        self.from = self.value;
        self.target = to;
        self.start = Some(Instant::now());
    }
    fn advance(&mut self, ms: f32, bounce: f32) {
        let Some(start) = self.start else { return };
        let t = (start.elapsed().as_secs_f32() * 1000. / ms).min(1.);
        // Ease out, overshooting just enough for a short spring settle.
        let x = t - 1.;
        self.value = self.target + (self.target - self.from) * x * x * ((bounce + 1.) * x + bounce);
        if t >= 1. {
            self.start = None;
            self.value = self.target;
        }
    }
}
#[derive(Default)]
pub struct Island {
    pub open: bool,
    tab: Tab,
    expand: Motion,
    marker: Motion,
    bt: Option<String>,
    total: Option<[u64; 2]>,
    top: data::Top,
    players: Vec<data::Media>,
    selected: String,
    recording: bool,
    history: Vec<clips::Clip>,
    feedback: &'static str,
}
impl Island {
    pub fn active(&self, tab: Tab) -> bool {
        self.open && self.tab == tab
    }
    pub fn dims(&self) -> (i32, i32) {
        let f = |a: i32, b: i32| a + ((b - a) as f32 * self.expand.value).round() as i32;
        (f(SMALL.0, LARGE.0), f(SMALL.1, LARGE.1))
    }
    pub fn origin(&self, anchor: Pos, screen: (i32, i32)) -> Pos {
        let (w, h) = self.dims();
        let mut p = anchor;
        p.x -= (w - SMALL.0) / 2;
        p.y -=
            (self.expand.value * (anchor.y + LARGE.1 + 70 - screen.1).max(0) as f32).round() as i32;
        clamp(p, screen, (w, h))
    }
    fn playing(&self) -> bool {
        self.active(Tab::Media) && self.players.first().is_some_and(|p| p.playing)
    }
    pub fn subscriptions(&self, list: &mut Vec<Subscription<Msg>>) {
        // Wake on the wall-clock minute boundary and recheck after suspend.
        list.push(Subscription::run(clock).map(Msg::Island));
        if self.open && self.tab != Tab::Clips {
            list.push(Subscription::run_with(self.tab, data::watch).map(Msg::Island))
        }
        if self.recording {
            list.push(Subscription::run(clips::watch).map(Msg::Island))
        }
        if self.expand.start.is_some() || self.marker.start.is_some() {
            list.push(
                iced::time::every(Duration::from_millis(16)).map(|_| Msg::Island(Action::Frame)),
            )
        }
    }
}
fn clock() -> impl iced::futures::Stream<Item = Action> {
    use iced::futures::SinkExt;
    iced::stream::channel(1, async move |mut out| {
        loop {
            let now = Local::now();
            tokio::time::sleep(Duration::from_millis(
                60010 - u64::from(now.second() * 1000 + now.timestamp_subsec_millis()),
            ))
            .await;
            if out.send(Action::Minute).await.is_err() {
                break;
            }
        }
    })
}
pub fn clamp(p: Pos, screen: (i32, i32), dims: (i32, i32)) -> Pos {
    Pos {
        x: p.x.clamp(0, (screen.0 - dims.0).max(0)),
        y: p.y.clamp(0, (screen.1 - dims.1).max(0)),
    }
}
impl App {
    pub fn island_position(&self, screen: (i32, i32)) -> Pos {
        let x = (screen.0 - SMALL.0) / 2;
        let left = (screen.0 - LARGE.0) / 2;
        let y = (0..INDEX)
            .filter(|&i| {
                self.visible[i]
                    && self.pos[i].x < left + LARGE.0
                    && self.pos[i].x + self.sizes[i].width() > left
            })
            .map(|i| self.pos[i].y + self.sizes[i].height() + 20)
            .max()
            .unwrap_or(56);
        let y = if y + SMALL.1 + 76 > screen.1 { 56 } else { y };
        clamp(Pos { x, y }, screen, SMALL)
    }
    pub fn island_layout(&self) -> Task<Msg> {
        let id = self.ids[INDEX];
        let (w, h) = self.island.dims();
        let p = self.island.origin(self.pos[INDEX], self.outputs[0].1);
        Task::batch([
            set_size(id, Some(w as u32), Some(h as u32)),
            set_margin(id, p.y, 0, 0, p.x),
        ])
    }
    pub fn island_event(&mut self, event: Action) -> Task<Msg> {
        if !self.visible[INDEX] || self.outputs.is_empty() {
            return Task::none();
        }
        let i = &mut self.island;
        match event {
            Action::Toggle => {
                i.feedback = "";
                i.open = !i.open;
                i.expand.aim(if i.open { 1. } else { 0. });
                if !i.open {
                    i.players.clear();
                    i.top = Default::default();
                }
            }
            Action::Choose(tab) => {
                if tab != i.tab {
                    i.tab = tab;
                    i.marker.aim(tab as u8 as f32);
                    i.feedback = "";
                    i.top = Default::default();
                    i.players.clear();
                }
            }
            Action::Frame => {
                i.marker.advance(245., 0.8);

                if i.expand.start.is_some() {
                    if i.open {
                        i.expand.advance(380., 0.85)
                    } else {
                        i.expand.advance(255., 0.)
                    }
                    return self.island_layout();
                }
            }
            Action::Equipment(bt, total) => {
                i.bt = bt;
                i.total = total;
            }
            Action::Ranking(top) if i.active(Tab::Apps) => i.top = top,
            Action::Players(mut players) if i.active(Tab::Media) => {
                if let Some(n) = players.iter().position(|p| p.bus == i.selected) {
                    players.rotate_left(n)
                }
                i.feedback = "";
                i.players = players
            }
            Action::NextPlayer if i.players.len() > 1 => {
                i.players.rotate_left(1);
                i.selected = i.players[0].bus.clone();
                i.feedback = "";
            }
            Action::Control(n) => {
                if let Some(player) = i.players.first()
                    && player.controls.get(n) == Some(&true)
                {
                    let bus = player.bus.clone();
                    return cosmic::task::future(async move {
                        Msg::Island(data::control(bus, ["Previous", "PlayPause", "Next"][n]).await)
                    });
                }
            }
            Action::Record => {
                i.recording = !i.recording;
                i.history.clear();
                i.feedback = "";
            }
            Action::Unavailable => {
                i.recording = false;
                i.history.clear();
                i.feedback = "当前桌面不支持剪贴板记录";
            }
            Action::Captured(text) if i.recording => clips::remember(&mut i.history, text),
            Action::Clear => {
                i.history.clear();
                i.feedback = "";
            }
            Action::Copy(n) => {
                if let Some(text) = i.history.get(n).cloned() {
                    return cosmic::task::future(
                        async move { Msg::Island(clips::restore(text).await) },
                    );
                }
            }
            Action::Feedback(s) => i.feedback = s,
            _ => (),
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capsule_stays_on_screen() {
        assert_eq!(crate::kind::KINDS[INDEX], crate::kind::Kind::Island);
        let mut island = Island::default();
        for value in [0., 0.4, 1., 1.03] {
            island.expand.value = value;
            let (w, h) = island.dims();
            for anchor in [Pos { x: 0, y: 60 }, Pos { x: 930, y: 600 }] {
                let p = island.origin(anchor, (1024, 700));
                assert!(p.x >= 0 && p.x + w <= 1024 && p.y >= 0 && p.y + h <= 700);
            }
        }
    }
}
