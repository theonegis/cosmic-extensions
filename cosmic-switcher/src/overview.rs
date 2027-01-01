// SPDX-License-Identifier: GPL-3.0-only
//! An explicit overview command reuses the switcher's event loop and capture pools.
use super::*;
pub use cosmic::cctk::wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::ExtWorkspaceHandleV1 as SpaceId;
use cosmic::iced::core::widget::{self, Operation, operation};
use cosmic::iced::{Alignment, Length, Rectangle, Size, Vector};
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
    Measure(Id),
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
    cards: widget::Id,
    glass: std::sync::Arc<std::sync::Mutex<backend::glass::Surface>>,
}

const RADIUS: f32 = 12.;
const CARD_PADDING: i32 = 10;

const COLUMN_GAP: i32 = 16;
const MIN_COLUMN: i32 = 280;

fn window_grid(size: (i32, i32), count: usize) -> (usize, i32, i32) {
    // Keep space for the surface margins, padding and scrollbar. Small
    // groups stay centred at the same scale as a three-window row.
    let available = size.0 - 100 + COLUMN_GAP;
    let capacity = (available / (MIN_COLUMN + COLUMN_GAP)).clamp(1, 5) as usize;
    let slots = count.clamp(1, capacity);
    let rows = count.div_ceil(slots).max(1);
    let cols = count.div_ceil(rows).max(1);
    let lanes = cols.max(capacity.min(3));
    let width = (available / lanes as i32 - COLUMN_GAP).clamp(180, 720);
    let height = ((size.1 - 330) / rows as i32 - 80).clamp(105, width * 2 / 3);
    // Size the backing before captures arrive, so live updates don't move
    // the targets. Preserve the inner margin around a 16:9 thumbnail.
    let inset = 2 * view::PREVIEW_INSET as i32;
    let max_width = 2 * CARD_PADDING + inset + (height - inset) * 16 / 9;
    (cols, width.min(max_width), height)
}

// A widget operation sees the actual logical coordinates, including scrolling.
// Mark just this output's cards and scrollable. The fixed strip precedes the grid.
struct Measure {
    cards: widget::Id,
    scroll: Option<(Rectangle, Vector)>,
    region: Vec<Rectangle>,
}

impl Operation<Vec<Rectangle>> for Measure {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<Vec<Rectangle>>)) {
        visit(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&widget::Id>,
        viewport: Rectangle,
        _: Rectangle,
        offset: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        if id == Some(&self.cards) {
            // Only include whole logical pixels inside a fractional viewport.
            let x = viewport.x.ceil();
            let y = viewport.y.ceil();
            let viewport = Rectangle {
                x,
                y,
                width: (viewport.x + viewport.width).floor() - x,
                height: (viewport.y + viewport.height).floor() - y,
            };
            self.scroll = Some((viewport, offset));
        }
    }

    fn container(&mut self, id: Option<&widget::Id>, bounds: Rectangle) {
        if id != Some(&self.cards) {
            return;
        }
        if let Some((viewport, offset)) = self.scroll {
            let bounds = bounds - offset;
            if bounds.intersects(&viewport) {
                // Clip after rounding so a partially visible edge stays straight.
                self.region.extend(
                    view::rounded_region(bounds, RADIUS)
                        .into_iter()
                        .filter_map(|r| r.intersection(&viewport)),
                );
            }
        } else {
            self.region.extend(view::rounded_region(bounds, RADIUS));
        }
    }

    fn finish(&self) -> operation::Outcome<Vec<Rectangle>> {
        operation::Outcome::Some(self.region.clone())
    }
}

fn page_range(total: usize, active: usize, capacity: usize) -> std::ops::Range<usize> {
    let start = active
        .saturating_sub(capacity / 2)
        .min(total.saturating_sub(capacity));
    start..(start + capacity).min(total)
}
// Tint only the card backing. Thumbnails, controls and text remain at full opacity.
fn card(active: bool) -> cosmic::theme::Container<'static> {
    cosmic::theme::Container::custom(move |theme| {
        let colors = theme.cosmic();
        let mut style = cosmic::theme::Container::primary(colors, false);
        style.background = Some(
            iced::Color {
                a: if colors.is_dark { 0.66 } else { 0.72 },
                ..colors.primary(false).base.into()
            }
            .into(),
        );
        style.border.radius = RADIUS.into();
        style.border.color = if active {
            colors.accent_color().into()
        } else {
            iced::Color {
                a: 0.32,
                ..iced::Color::WHITE
            }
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
    pub fn frame(&self, count: usize) -> Size {
        let (_, width, ph) = window_grid(self.size, count);
        Size::new((width - 2 * CARD_PADDING) as f32, ph as f32)
    }
    pub fn view<'a>(&self, app: &'a App) -> Element<'a, Msg> {
        let mut tabs = w::row([]).spacing(12).align_y(Alignment::Center);
        let frame = Size::new(156., 96.);
        let page = self.page(app);
        for s in &page {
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
                .id(self.cards.clone())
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
        let (cols, width, ph) = window_grid(self.size, list.len());
        let mut grid = w::column([]).spacing(14).align_x(Alignment::Center);
        if list.is_empty() {
            grid = grid.push(
                w::container(w::text::title3("当前工作区暂无窗口"))
                    .padding([10, 16])
                    .id(self.cards.clone())
                    .class(card(false)),
            );
        }
        for chunk in list.chunks(cols) {
            let mut row = w::row([]).spacing(COLUMN_GAP as u16);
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
                let frame = Size::new((width - 2 * CARD_PADDING) as f32, ph as f32);
                let img = w::container(view::preview(app, win, frame))
                    .center_x(Length::Fixed(frame.width))
                    .center_y(Length::Fixed(frame.height));
                let hit = w::mouse_area(img)
                    .on_press(Msg::Overview(Input::Grab(win.handle.clone())))
                    .on_release(Msg::Overview(Input::Release(win.handle.clone())));
                row = row.push(
                    w::container(w::column([]).push(title).push(hit))
                        .padding(CARD_PADDING as u16)
                        .width(width as f32)
                        .id(self.cards.clone())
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
            .push(
                w::scrollable(grid)
                    .id(self.cards.clone())
                    .on_scroll(move |_| Msg::Overview(Input::Measure(id)))
                    .height(Length::Fill),
            );
        let content = iced::widget::sensor(content.width(Length::Fill).height(Length::Fill))
            .key((page.len(), list.len(), self.size, app.glass.is_some()))
            .on_show(move |_| Msg::Overview(Input::Measure(id)))
            .on_resize(move |_| Msg::Overview(Input::Measure(id)));
        w::mouse_area(content)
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
                cards: widget::Id::unique(),
                glass: Default::default(),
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
            Input::Measure(id) => {
                if let Some(screen) = b.screens.iter().find(|s| s.id == id)
                    && let Some(glass) = self.glass.clone()
                {
                    let surface = screen.glass.clone();
                    return iced::runtime::task::widget(Measure {
                        cards: screen.cards.clone(),
                        scroll: None,
                        region: Vec::new(),
                    })
                    .then(move |region| glass.apply(id, surface.clone(), region));
                }
            }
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
    fn compact_grid_balances_rows_and_bounds_the_glass() {
        for screen in [(1280, 800), (1560, 1040)] {
            let (_, width, height) = window_grid(screen, 3);
            for n in 1..=3 {
                assert_eq!(window_grid(screen, n), (n, width, height));
            }
            assert_eq!(window_grid(screen, 4).0, 4);
            assert_eq!(window_grid(screen, 5).0, 3);
            assert_eq!(window_grid(screen, 7).0, 4);
        }
        assert_eq!(window_grid((1024, 768), 4).0, 2);
        assert_eq!(window_grid((800, 600), 3).0, 2);
        for screen in [(800, 600), (1080, 1920), (1560, 1040), (3440, 1440)] {
            for n in 0..=32 {
                let (cols, w, h) = window_grid(screen, n);
                assert!((180..=720).contains(&w));
                assert!(w * cols as i32 + 16 * (cols as i32 - 1) <= screen.0 - 84);
                let edge = 2 * (CARD_PADDING + view::PREVIEW_INSET as i32);
                assert!((w - edge) * 9 <= (h - 2 * view::PREVIEW_INSET as i32) * 16);
            }
        }
    }
    #[test]
    fn only_card_backgrounds_are_translucent() {
        use iced::widget::container::Catalog;
        for mut theme in [cosmic::Theme::light(), cosmic::Theme::dark()] {
            theme.transparent = true;
            for active in [false, true] {
                let style = theme.style(&card(active));
                let alpha = if theme.cosmic().is_dark { 0.66 } else { 0.72 };
                assert!(
                    matches!(style.background, Some(iced::Background::Color(c)) if c.a == alpha)
                );
                assert_eq!(style.text_color.unwrap().a, 1.);
                assert_eq!(style.icon_color.unwrap().a, 1.);
            }
        }
    }
    #[test]
    fn blur_tracks_scrolling_without_leaking_into_gaps_or_other_outputs() {
        let id = widget::Id::unique();
        let rect = |x, y, width, height| Rectangle {
            x,
            y,
            width,
            height,
        };
        let mut measure = Measure {
            cards: id.clone(),
            scroll: None,
            region: Vec::new(),
        };
        measure.container(Some(&id), rect(10., 8., 100., 76.));
        measure.scroll = Some((rect(0., 100., 340., 180.), Vector::new(0., 40.25)));
        for y in [100., 216., 332.] {
            measure.container(Some(&id), rect(10., y, 100., 100.));
        }
        measure.container(Some(&widget::Id::unique()), rect(120., 140., 100., 100.));
        let inside = |x, y| {
            measure
                .region
                .iter()
                .any(|r| r.contains(iced::Point::new(x, y)))
        };
        assert!(inside(40., 12.) && !inside(10., 8.));
        assert!(inside(10., 100.) && !inside(50., 99.));
        assert!(inside(40., 159.) && !inside(40., 160.));
        assert!(!inside(10., 176.) && inside(40., 176.));
        assert!(!inside(40., 300.) && !inside(160., 120.));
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
