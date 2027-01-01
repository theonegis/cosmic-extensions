// SPDX-License-Identifier: GPL-3.0-only
//! An explicit overview command reuses the switcher's event loop and capture pools.
use super::*;
pub use cosmic::cctk::wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::ExtWorkspaceHandleV1 as SpaceId;
use cosmic::iced::{Alignment, Length, Size};
use cosmic::{Element, widget as w};
#[derive(Debug, Clone)]
pub struct Space {
    pub handle: SpaceId,
    pub active: bool,
    pub pinned: bool,
    pub outputs: Vec<WlOutput>,
    pub index: usize,
}
#[derive(Debug, Clone)]
pub enum Change {
    Switch(SpaceId),
    Reorder(SpaceId, SpaceId, bool),
    Pin(SpaceId),
    Move(Handle, SpaceId, WlOutput),
    Close(Handle),
}
#[derive(Debug, Clone)]
pub enum Input {
    Step(bool),
    Confirm,
    Grab(Handle),
    Release(Handle),
    GrabSpace(SpaceId),
    Target(SpaceId, WlOutput),
    Type(String),
    Wheel(Id, iced::mouse::ScrollDelta),
    Change(Change),
    Reset,
}
#[derive(Default, serde::Deserialize)]
struct Settings {
    #[serde(default)]
    action_on_typing: Typing,
}
#[derive(Default, serde::Deserialize)]
enum Typing {
    #[default]
    None,
    OpenApplications,
    OpenLauncher,
}
impl Typing {
    fn command(&self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::OpenApplications => Some("cosmic-app-library"),
            Self::OpenLauncher => Some("cosmic-launcher"),
        }
    }
}
enum Drag {
    Window(Handle),
    Workspace(SpaceId),
}
pub struct Board {
    pub screens: Vec<Screen>,
    drag: Option<Drag>,
    typing: Typing,
    wheel: f32,
}
pub struct Screen {
    pub id: Id,
    pub(super) out: WlOutput,
    size: (i32, i32),
}
fn page_range(total: usize, active: usize, capacity: usize) -> std::ops::Range<usize> {
    let start = active
        .saturating_sub(capacity / 2)
        .min(total.saturating_sub(capacity));
    start..(start + capacity).min(total)
}
// Keep titles legible over desktop widgets without tinting the space between cards.
fn card(active: bool) -> cosmic::theme::Container<'static> {
    cosmic::theme::Container::custom(move |theme| {
        let colors = theme.cosmic();
        let mut style = cosmic::theme::Container::primary(colors, false);
        style.border.color = if active {
            colors.accent_color().into()
        } else {
            colors.primary_container_divider().into()
        };
        style.border.width = if active { 2. } else { 1. };
        style
    })
}
impl Screen {
    pub(super) fn resize(&mut self, size: (i32, i32)) -> Effect {
        self.size = size;
        set_size(
            self.id,
            Some((size.0 - 48).max(320) as u32),
            Some((size.1 - 110).max(260) as u32),
        )
    }
    pub(super) fn page<'a>(&self, app: &'a App) -> Vec<&'a Space> {
        let spaces = self.spaces(app);
        let active = spaces.iter().position(|s| s.active).unwrap_or_default();
        let capacity = ((self.size.0 - 130) / 192).clamp(1, 6) as usize;
        spaces[page_range(spaces.len(), active, capacity)].to_vec()
    }
    fn spaces<'a>(&self, app: &'a App) -> Vec<&'a Space> {
        app.spaces
            .iter()
            .filter(|s| s.outputs.contains(&self.out))
            .collect()
    }
    pub fn visible<'a>(&self, app: &'a App) -> Vec<&'a Window> {
        let spaces = self.spaces(app);
        let current = spaces.iter().find(|s| s.active);
        app.windows
            .iter()
            .filter(|w| {
                w.info.output.contains(&self.out)
                    && (w.info.workspace.is_empty()
                        || current.is_none_or(|s| w.info.workspace.contains(&s.handle)))
            })
            .collect()
    }
    fn geometry(&self, count: usize) -> (usize, i32, i32) {
        let cols = ((count as f32).sqrt().ceil() as usize)
            .clamp(1, 5)
            .min((self.size.0 / 236).max(1) as usize);
        let width = ((self.size.0 - 100) / cols as i32 - 18).clamp(180, 720);
        let rows = count.div_ceil(cols).max(1) as i32;
        let ph = (((self.size.1 - 330) / rows) - 80).clamp(105, width * 2 / 3);
        (cols, width, ph)
    }
    pub fn frame(&self, count: usize) -> Size {
        let (_, width, ph) = self.geometry(count);
        Size::new((width - 20) as f32, ph as f32)
    }
    pub fn view<'a>(&self, app: &'a App) -> Element<'a, Msg> {
        let mut tabs = w::row([]).spacing(12).align_y(Alignment::Center);
        let frame = Size::new(156., 96.);
        for s in self.page(app) {
            let mut icons = w::row([]).spacing(6).height(30);
            for win in app
                .windows
                .iter()
                .filter(|w| w.info.workspace.contains(&s.handle))
                .take(4)
            {
                icons = icons.push(view::icon(app, win, 24))
            }
            let label = if s.active {
                format!("●  工作区 {}", s.index)
            } else {
                format!("工作区 {}", s.index)
            };
            let title = w::row([])
                .align_y(Alignment::Center)
                .push(
                    w::text::heading(if s.pinned {
                        format!("{label} · 固定")
                    } else {
                        label
                    })
                    .width(Length::Fill),
                )
                .push(
                    w::button::icon(w::icon::from_name("pin-symbolic"))
                        .on_press(Msg::Overview(Input::Change(Change::Pin(s.handle.clone())))),
                );
            let content = if let Some(image) = app.thumbnails.get(&s.handle) {
                view::image(image, frame)
            } else {
                icons.into()
            };
            let shot = w::container(content)
                .center_x(frame.width)
                .center_y(frame.height);
            let tab = w::container(w::column([]).spacing(4).push(shot).push(title))
                .class(card(s.active))
                .width(176)
                .padding(10);
            tabs = tabs.push(
                w::mouse_area(tab)
                    .on_press(Msg::Overview(Input::GrabSpace(s.handle.clone())))
                    .on_release(Msg::Overview(Input::Target(
                        s.handle.clone(),
                        self.out.clone(),
                    ))),
            );
        }
        let list = self.visible(app);
        let (cols, width, ph) = self.geometry(list.len());
        let mut grid = w::column([]).spacing(14);
        if list.is_empty() {
            grid = grid.push(
                w::container(w::text::title3("当前工作区暂无窗口"))
                    .padding([10, 16])
                    .class(card(false)),
            );
        }
        for chunk in list.chunks(cols) {
            let mut row = w::row([]).spacing(16);
            for win in chunk {
                let close = w::button::icon(w::icon::from_name("window-close-symbolic")).on_press(
                    Msg::Overview(Input::Change(Change::Close(win.handle.clone()))),
                );
                let title = w::row([])
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(view::icon(app, win, 24))
                    .push(
                        w::text::body(win.info.title.clone())
                            .width(Length::Fill)
                            .ellipsize(iced::core::text::Ellipsize::End(
                                iced::core::text::EllipsizeHeightLimit::Lines(1),
                            )),
                    )
                    .push(close);
                let frame = Size::new((width - 20) as f32, ph as f32);
                let img = w::container(view::preview(app, win, frame))
                    .center_x(Length::Fixed(frame.width))
                    .center_y(Length::Fixed(frame.height));
                let hit = w::mouse_area(img)
                    .on_press(Msg::Overview(Input::Grab(win.handle.clone())))
                    .on_release(Msg::Overview(Input::Release(win.handle.clone())));
                row = row.push(
                    w::container(w::column([]).push(title).push(hit))
                        .padding(10)
                        .width(width as f32)
                        .class(card(false)),
                );
            }
            grid = grid.push(row);
        }
        let id = self.id;
        let strip = w::mouse_area(w::container(tabs).center_x(Length::Fill))
            .on_scroll(move |d| Msg::Overview(Input::Wheel(id, d)));
        let content = w::column([])
            .align_x(Alignment::Center)
            .padding(18)
            .spacing(24)
            .push(strip)
            .push(w::scrollable(grid).height(Length::Fill));
        w::mouse_area(content.width(Length::Fill).height(Length::Fill))
            .on_release(Msg::Overview(Input::Reset))
            .into()
    }
}
impl App {
    pub(super) fn board(&mut self) -> Effect {
        if self.overview.is_some() || self.session.is_some() {
            return self.hide();
        }
        use cosmic::cosmic_config::{Config, ConfigGet};
        if self.outputs.is_empty() {
            return Task::none();
        }
        let mut screens = vec![];
        let mut effects = vec![];
        for (out, size) in self.outputs.iter().cloned() {
            let id = Id::unique();
            screens.push(Screen {
                id,
                out: out.clone(),
                size,
            });
            effects.push(cosmic::surface::surface_task::<Msg>(
                cosmic::surface::action::simple_layer_shell::<Msg>(
                    Default::default,
                    move || SctkLayerSurfaceSettings {
                        id,
                        keyboard_interactivity: KeyboardInteractivity::Exclusive,
                        namespace: "cosmic-workspace-overview".into(),
                        layer: Layer::Top,
                        size: Some((
                            Some((size.0 - 48).max(320) as u32),
                            Some((size.1 - 110).max(260) as u32),
                        )),
                        output: IcedOutput::Output(out.clone()),
                        anchor: Anchor::empty(),
                        ..Default::default()
                    },
                    None::<fn() -> cosmic::Element<'static, cosmic::Action<Msg>>>,
                ),
            ));
        }
        if let Some(win) = self.windows.first() {
            screens.sort_by_key(|s| !win.info.output.contains(&s.out))
        }
        let typing = Config::new("com.system76.CosmicComp", 1)
            .and_then(|c| c.get::<Settings>("workspaces"))
            .unwrap_or_default()
            .action_on_typing;
        self.overview = Some(Board {
            screens,
            drag: None,
            typing,
            wheel: 0.,
        });
        self.captures();
        effects.push(self.refresh_icons());
        overview_bus::notify(self, true);
        Task::batch(effects)
    }
    fn step_space(&self, screen: &Screen, back: bool) {
        let spaces = screen.spaces(self);
        if let Some(idx) = spaces.iter().position(|s| s.active) {
            let n = switcher::cycle(idx, spaces.len(), back);
            self.send(Cmd::Change(Change::Switch(spaces[n].handle.clone())))
        }
    }
    pub(super) fn overview_input(&mut self, input: Input) -> Effect {
        let Some(b) = self.overview.as_ref() else {
            return Task::none();
        };

        match input {
            Input::Change(c) => {
                self.overview.as_mut().unwrap().drag = None;
                self.send(Cmd::Change(c))
            }
            Input::Grab(h) => self.overview.as_mut().unwrap().drag = Some(Drag::Window(h)),
            Input::GrabSpace(id) => {
                self.overview.as_mut().unwrap().drag = Some(Drag::Workspace(id))
            }
            Input::Reset => self.overview.as_mut().unwrap().drag = None,
            Input::Step(back) => self.step_space(&b.screens[0], back),
            Input::Wheel(id, delta) => {
                use iced::mouse::ScrollDelta;
                let b = self.overview.as_mut().unwrap();
                let amount = match delta {
                    ScrollDelta::Lines { x, y } => x + y,
                    ScrollDelta::Pixels { x, y } => (x + y) / 80.,
                };
                if b.wheel.signum() != amount.signum() {
                    b.wheel = 0.
                }
                b.wheel += amount;
                if b.wheel.abs() >= 1. {
                    b.wheel = 0.;
                    if let Some(screen) = self
                        .overview
                        .as_ref()
                        .unwrap()
                        .screens
                        .iter()
                        .find(|s| s.id == id)
                    {
                        self.step_space(screen, amount > 0.);
                    }
                }
            }
            Input::Type(key) => {
                if let Some(command) = b.typing.command() {
                    // Use the session's existing input route. Never interpret typed text as shell.
                    let hide = self.hide();
                    tokio::spawn(async move {
                        if let Err(e) = tokio::process::Command::new(command)
                            .arg("input")
                            .arg(key)
                            .status()
                            .await
                        {
                            log::warn!("overview search unavailable: {e}");
                        }
                    });
                    return hide;
                }
            }
            Input::Confirm => {
                if let Some(w) = b.screens[0].visible(self).first() {
                    self.send(Cmd::ActivateToplevel(w.handle.clone()));
                }
                return self.hide();
            }
            Input::Release(h) => {
                if matches!(self.overview.as_mut().unwrap().drag.take(), Some(Drag::Window(start)) if start==h)
                {
                    self.send(Cmd::ActivateToplevel(h));
                    return self.hide();
                }
            }
            Input::Target(id, out) => {
                let drag = self.overview.as_mut().unwrap().drag.take();
                let Some(target) = self.spaces.iter().find(|s| s.handle == id) else {
                    return Task::none();
                };
                let change = match drag {
                    Some(Drag::Window(h)) => Change::Move(h, id, out),
                    Some(Drag::Workspace(from)) if from != id => {
                        let Some(source) = self.spaces.iter().find(|s| s.handle == from) else {
                            return Task::none();
                        };
                        let after = source.outputs == target.outputs && source.index < target.index;
                        Change::Reorder(from, id, after)
                    }
                    Some(Drag::Workspace(_)) if target.active => return self.hide(),
                    Some(Drag::Workspace(_)) => Change::Switch(id),
                    None => return Task::none(),
                };
                self.send(Cmd::Change(change));
            }
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cards_stay_opaque_when_theme_transparency_is_enabled() {
        use iced::widget::container::Catalog;
        for mut theme in [cosmic::Theme::light(), cosmic::Theme::dark()] {
            theme.transparent = true;
            for active in [false, true] {
                let style = theme.style(&card(active));
                assert!(matches!(style.background, Some(iced::Background::Color(c)) if c.a == 1.));
            }
        }
    }
    #[test]
    fn bounded_pages_always_include_active() {
        for n in 1..30 {
            for a in 0..n {
                for width in 1..7 {
                    let r = page_range(n, a, width);
                    assert!(r.contains(&a) && r.len() == width.min(n) && r.end <= n);
                }
            }
        }
    }
    #[test]
    fn typing_follows_comp_settings() {
        for (action, cmd) in [
            ("None", None),
            ("OpenLauncher", Some("cosmic-launcher")),
            ("OpenApplications", Some("cosmic-app-library")),
        ] {
            let config = format!("(workspace_mode: OutputBound, action_on_typing:{action},)");
            assert_eq!(
                ron::from_str::<Settings>(&config)
                    .unwrap()
                    .action_on_typing
                    .command(),
                cmd
            );
        }
        assert!(
            ron::from_str::<Settings>("(workspace_mode:Global,)")
                .unwrap()
                .action_on_typing
                .command()
                .is_none()
        )
    }
}
