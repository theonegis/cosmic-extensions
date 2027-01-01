mod art;
mod clips;
mod data;
mod icons;
mod view;
use crate::{App, Msg, Pos};
use chrono::{Local, Timelike};
use cosmic::{
    app::Task,
    iced::{
        self, Subscription,
        platform_specific::shell::commands::layer_surface::{set_margin, set_padding, set_size},
        runtime::{
            self,
            platform_specific::{
                self,
                wayland::{
                    self,
                    layer_surface::{self, IcedMargin},
                },
            },
        },
    },
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
type Cover = Option<iced::core::image::Handle>;
pub use view::card;

pub const INDEX: usize = 4; // Stable slot in layout.json and visible.json
pub const SMALL: (i32, i32) = (276, 56);
const LARGE: (i32, i32) = (440, 354);
pub const RADIUS: u32 = 28;
// Keep the visual buffer mapped at one size through the spring overshoot.
pub const FRAME: (i32, i32) = (448, 368);
pub fn padding((w, h): (i32, i32)) -> IcedMargin {
    let left = (FRAME.0 - w) / 2;
    let top = (FRAME.1 - h) / 2;
    IcedMargin {
        left,
        top,
        right: FRAME.0 - w - left,
        bottom: FRAME.1 - h - top,
    }
}
pub fn body((w, h): (i32, i32)) -> Vec<iced::Rectangle> {
    let pad = padding((w, h));
    if h <= SMALL.1 {
        return vec![];
    }
    vec![iced::Rectangle {
        x: pad.left as f32,
        y: (pad.top + SMALL.1) as f32,
        width: w as f32,
        height: (h - SMALL.1) as f32,
    }]
}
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
    Hover(Instant, bool),
    Choose(Tab),
    Frame,
    Minute,
    Equipment(Option<String>, Option<[u64; 2]>),
    Ranking(data::Top),
    Players(Vec<data::Media>),
    Cover(Arc<str>, Cover),
    Scrub(data::Track, i32),
    Seek,
    Tick,
    NextPlayer,
    Control(String, usize),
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
        // Ease both ends of the contraction, including reversals mid-expansion.
        if bounce == 0. {
            self.value = self.from + (self.target - self.from) * t * t * (3. - 2. * t);
        } else {
            let x = t - 1.;
            self.value =
                self.target + (self.target - self.from) * x * x * ((bounce + 1.) * x + bounce);
        }
        if t >= 1. {
            self.start = None;
            self.value = self.target;
        }
    }
}
#[derive(Default)]
pub struct Island {
    open: bool,
    pressed: Option<Action>,
    hover: Option<Instant>,
    paused: Option<Instant>,
    tab: Tab,
    expand: Motion,
    marker: Motion,
    bt: Option<String>,
    total: Option<[u64; 2]>,
    top: data::Top,
    ranked_at: Option<Instant>,
    warm_start: bool,
    players: Vec<data::Media>,
    selected: String,
    preferred: Tab,
    cover: Option<(Arc<str>, Cover)>,
    slider_id: u64,
    scrub: Option<(data::Track, i64)>,
    recording: bool,
    history: Vec<clips::Clip>,
    feedback: &'static str,
}
const RECORDING_PREF: &str = "clipboard-recording.json";
impl Island {
    pub fn restore() -> Self {
        Self {
            recording: crate::read::<bool>(RECORDING_PREF).unwrap_or(false),
            ..Self::default()
        }
    }
    pub fn hover(&mut self, inside: bool) -> Task<Msg> {
        // Invalidate delayed events on re-entry, quick passes and pointer grabs.
        self.hover = None;
        if self.open == inside || self.paused.is_some() || self.scrub.is_some() {
            return Task::none();
        }
        let ticket = Instant::now();
        self.hover = Some(ticket);
        cosmic::task::future(async move {
            tokio::time::sleep(Duration::from_millis(if inside { 120 } else { 140 })).await;
            Msg::Island(Action::Hover(ticket, inside))
        })
    }
    pub fn grab(&mut self, point: iced::Point) {
        self.pressed = view::control_at(self, point);
        self.hover = None;
        self.paused = Some(Instant::now());
    }
    pub fn click(&mut self) -> Option<Action> {
        self.pressed.take()
    }
    pub fn release(&mut self) {
        self.pressed = None;
        if let Some(time) = self.paused.take()
            && let Some(start) = &mut self.expand.start
        {
            *start += time.elapsed();
        }
    }
    // Decide once on entry: changing a subscription key during refresh would
    // discard the process counters needed for the next interval.
    fn enter_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.warm_start = tab == Tab::Apps
            && self
                .ranked_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(30));
        if tab == Tab::Apps && !self.warm_start {
            self.top = Default::default();
        }
    }
    fn transition(&mut self, ticket: Instant, inside: bool) {
        if self.hover == Some(ticket) {
            self.hover = None;
            if inside {
                let tab = if let Some(n) = self.players.iter().position(|p| p.playing) {
                    self.players.rotate_left(n);
                    self.selected = self.players[0].bus.clone();
                    Tab::Media
                } else {
                    self.preferred
                };
                self.enter_tab(tab);
                self.marker = Motion {
                    value: self.tab as u8 as f32,
                    ..Default::default()
                };
            }
            self.open = inside;
            self.expand.aim(if inside { 1. } else { 0. });
        }
    }
    pub fn active(&self, tab: Tab) -> bool {
        self.open && self.tab == tab
    }
    pub fn dims(&self) -> (i32, i32) {
        let f = |a: i32, b: i32| a + ((b - a) as f32 * self.expand.value).round() as i32;
        (f(SMALL.0, LARGE.0), f(SMALL.1, LARGE.1))
    }
    pub fn origin(&self, anchor: Pos, screen: (i32, i32)) -> Pos {
        let (w, h) = self.dims();
        self.limit(
            Pos {
                x: anchor.x - (w - SMALL.0) / 2,
                y: anchor.y,
            },
            screen,
            (w, h),
        )
    }
    fn limit(&self, p: Pos, screen: (i32, i32), dims: (i32, i32)) -> Pos {
        // Reserve space above the dock progressively, including while dragging.
        let bottom = (70. * self.expand.value.min(1.)).round() as i32;
        clamp(p, (screen.0, screen.1 - bottom), dims)
    }
    fn playing(&self) -> bool {
        self.tab == Tab::Media && self.players.first().is_some_and(|p| p.playing)
    }
    fn displayed(&self) -> Option<&data::Media> {
        if self.active(Tab::Media) {
            self.players.first()
        } else {
            self.players.iter().find(|p| p.playing)
        }
    }
    pub fn subscriptions(&self, list: &mut Vec<Subscription<Msg>>) {
        // Wake on the wall-clock minute boundary and recheck after suspend.
        list.push(Subscription::run(clock).map(Msg::Island));
        list.push(Subscription::run(data::playback).map(Msg::Island));
        if let Some(player) = self.displayed()
            && !player.art.is_empty()
            && self
                .cover
                .as_ref()
                .is_none_or(|(key, _)| *key != player.art)
        {
            list.push(Subscription::run_with(player.art.clone(), art::watch).map(Msg::Island));
        }
        if self.open && self.playing() && self.scrub.is_none() {
            list.push(
                iced::time::every(Duration::from_millis(250)).map(|_| Msg::Island(Action::Tick)),
            );
        }
        if self.open && matches!(self.tab, Tab::Device | Tab::Apps) {
            list.push(
                Subscription::run_with((self.tab, self.warm_start), data::watch).map(Msg::Island),
            )
        }
        if self.recording {
            list.push(Subscription::run(clips::watch).map(Msg::Island))
        }
        if self.paused.is_none() && (self.expand.start.is_some() || self.marker.start.is_some()) {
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
        let pad = padding((w, h));
        let input = runtime::task::effect(runtime::Action::PlatformSpecific(
            platform_specific::Action::Wayland(wayland::Action::LayerSurface(
                layer_surface::Action::InputZone {
                    id,
                    zone: Some(body((w, h))),
                },
            )),
        ));
        Task::batch([
            input,
            set_margin(id, p.y - pad.top, 0, 0, p.x - pad.left),
            set_padding(id, pad),
            set_size(self.island_handle, Some(w as u32), Some(SMALL.1 as u32)),
            set_margin(self.island_handle, p.y, 0, 0, p.x),
        ])
    }
    pub fn move_island(&mut self, pos: Pos) -> Task<Msg> {
        let screen = self.outputs[0].1;
        let dims = self.island.dims();
        let next = self.island.limit(pos, screen, dims);
        self.pos[INDEX] = clamp(
            Pos {
                x: next.x + (dims.0 - SMALL.0) / 2,
                y: next.y,
            },
            screen,
            SMALL,
        );
        let pad = padding(dims);
        set_margin(self.ids[INDEX], next.y - pad.top, 0, 0, next.x - pad.left)
    }
    pub fn island_event(&mut self, event: Action) -> Task<Msg> {
        if !self.visible[INDEX] || self.outputs.is_empty() {
            return Task::none();
        }
        let i = &mut self.island;
        match event {
            Action::Hover(ticket, inside) => i.transition(ticket, inside),
            Action::Choose(tab) => {
                i.preferred = tab;
                if tab != i.tab {
                    i.scrub = None;
                    i.enter_tab(tab);
                    i.marker.aim(tab as u8 as f32);
                    i.feedback = "";
                }
            }
            Action::Frame if i.paused.is_none() => {
                i.marker.advance(245., 0.8);

                if i.expand.start.is_some() {
                    let screen = self.outputs[0].1;
                    let before = i.origin(self.pos[INDEX], screen);
                    if i.open {
                        i.expand.advance(380., 0.85)
                    } else {
                        i.expand.advance(300., 0.);
                        if i.expand.start.is_none() {
                            i.feedback = "";
                        }
                    }
                    // Wayland does not send a new motion event when we resize
                    // under a stationary pointer. Rebase the last local position.
                    if let Some((id, p)) = &mut self.cursor
                        && *id == self.island_handle
                    {
                        let after = i.origin(self.pos[INDEX], screen);
                        p.x += (before.x - after.x) as f32;
                        p.y += (before.y - after.y) as f32;
                    }
                    return self.island_layout();
                }
            }
            Action::Equipment(bt, total) => {
                i.bt = bt;
                i.total = total;
            }
            Action::Ranking(top) if i.active(Tab::Apps) => {
                i.ranked_at = (!top.cpu.is_empty()).then(Instant::now);
                i.top = top;
            }
            Action::Players(mut players) => {
                if let Some(n) = players.iter().position(|p| p.bus == i.selected) {
                    players.rotate_left(n)
                }
                if i.tab == Tab::Media {
                    i.feedback = "";
                }
                if i.players.first().and_then(|p| p.seek.as_ref())
                    != players.first().and_then(|p| p.seek.as_ref())
                {
                    i.slider_id = i.slider_id.wrapping_add(1);
                }
                i.players = players;
                if let Some((track, _)) = &i.scrub
                    && i.players.first().and_then(|p| p.seek.as_ref()) != Some(track)
                {
                    i.scrub = None;
                    return i.hover(self.island_inside.contains(&true));
                }
            }
            Action::Cover(key, cover) if i.displayed().is_some_and(|p| p.art == key) => {
                i.cover = Some((key, cover));
            }
            Action::Scrub(track, value)
                if i.active(Tab::Media)
                    && i.players.first().and_then(|p| p.seek.as_ref()) == Some(&track) =>
            {
                i.hover = None;
                let target = (track.length as f64 * f64::from(value.clamp(0, 10000)) / 10000.)
                    .round() as i64;
                i.scrub = Some((track, target));
            }
            Action::Seek => {
                if let Some((track, target)) = i.scrub.take()
                    && let Some(player) = i
                        .players
                        .first_mut()
                        .filter(|p| p.seek.as_ref() == Some(&track))
                {
                    player.position = Some(target);
                    player.sampled = Some(Instant::now());
                    return Task::batch([
                        i.hover(self.island_inside.contains(&true)),
                        cosmic::task::future(async move {
                            Msg::Island(data::control(data::Command::Seek(track, target)).await)
                        }),
                    ]);
                }
            }
            Action::NextPlayer if i.players.len() > 1 => {
                i.scrub = None;
                i.slider_id = i.slider_id.wrapping_add(1);
                i.players.rotate_left(1);
                i.selected = i.players[0].bus.clone();
                i.feedback = "";
            }
            Action::Control(bus, n) => {
                if i.players
                    .iter()
                    .any(|p| p.bus == bus && p.controls.get(n) == Some(&true))
                {
                    return cosmic::task::future(async move {
                        Msg::Island(
                            data::control(data::Command::Transport(
                                bus,
                                ["Previous", "PlayPause", "Next"][n],
                            ))
                            .await,
                        )
                    });
                }
            }
            Action::Record => {
                let enabled = !i.recording;
                i.history.clear();
                // Only explicit user actions change the saved preference.
                // In particular, a missing Wayland protocol is session-local.
                match crate::save(RECORDING_PREF, &enabled) {
                    Ok(()) => {
                        i.recording = enabled;
                        i.feedback = "";
                    }
                    Err(error) => {
                        i.recording = false;
                        eprintln!("无法保存剪贴板开关 {error}");
                        i.feedback = "开关保存失败，本次已停用。请检查配置目录权限。";
                    }
                }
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
    fn hover_cancels_on_fast_pass_reentry_and_drag() {
        let mut island = Island::default();
        let _ = island.hover(true);
        let enter = island.hover.unwrap();
        let _ = island.hover(false);
        island.transition(enter, true);
        assert!(!island.open);
        let _ = island.hover(true);
        island.transition(island.hover.unwrap(), true);
        assert!(island.open);
        let _ = island.hover(false);
        let leave = island.hover.unwrap();
        let _ = island.hover(true);
        island.transition(leave, false);
        assert!(island.open);
        let _ = island.hover(false);
        let leave = island.hover.unwrap();
        island.grab(iced::Point::ORIGIN);
        island.transition(leave, false);
        assert!(island.open);
        island.release();
        let _ = island.hover(false);
        island.transition(island.hover.unwrap(), false);
        assert!(!island.open);
    }
    #[test]
    fn compact_controls_stay_centered_and_target_the_playing_source() {
        let mut island = Island::default();
        island.players.push(data::Media::default());
        island.players.push(data::Media {
            bus: "active".into(),
            controls: [false, true, true],
            playing: true,
            ..Default::default()
        });
        for progress in [0., 0.5, 1.] {
            island.expand.value = progress;
            let center = island.dims().0 as f32 / 2.;
            let hit = |dx| view::control_at(&island, iced::Point::new(center + dx, 28.));
            assert!(matches!(hit(72.), Some(Action::Control(bus,1)) if bus == "active"));
            assert!(matches!(hit(109.), Some(Action::Control(bus,2)) if bus == "active"));
            assert!(hit(-25.).is_none());
        }
        island.players[1].playing = false;
        assert!(view::control_at(&island, iced::Point::new(292., 28.)).is_none());
    }
    #[test]
    fn recent_rankings_survive_tab_switch_and_expire_on_reopen() {
        let mut i = Island::default();
        i.top.cpu.push(("sample".into(), 7.));
        i.ranked_at = Some(Instant::now() - Duration::from_secs(29));
        i.enter_tab(Tab::Device);
        i.enter_tab(Tab::Apps);
        assert!(i.warm_start);
        assert_eq!(i.top.cpu[0].1, 7.);
        i.preferred = Tab::Apps;
        i.ranked_at = Some(Instant::now() - Duration::from_secs(31));
        let _ = i.hover(true);
        i.transition(i.hover.unwrap(), true);
        assert!(i.active(Tab::Apps));
        assert!(!i.warm_start && i.top.cpu.is_empty());
    }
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
