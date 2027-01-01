// SPDX-License-Identifier: GPL-3.0-only
//! An explicit overview command reuses the switcher's event loop and capture pools.
use super::*;
use cosmic::cctk::wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::ExtWorkspaceHandleV1 as SpaceId;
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
    Target(SpaceId),
    Change(Change),
    Reset,
}
pub struct Board {
    pub id: Id,
    pub(super) out: WlOutput,
    size: (i32, i32),
    drag: Option<Handle>,
}
impl Board {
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
        let ph = (((self.size.1 - 210) / rows) - 80).clamp(105, width * 2 / 3);
        (cols, width, ph)
    }
    pub fn frame(&self, count: usize) -> Size {
        let (_, width, ph) = self.geometry(count);
        Size::new((width - 20) as f32, ph as f32)
    }
    pub fn view<'a>(&self, app: &'a App) -> Element<'a, Msg> {
        let mut tabs = w::row([]).spacing(12).align_y(Alignment::Center);
        for s in self.spaces(app) {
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
            let tab = w::container(w::column([]).spacing(4).push(icons).push(title))
                .class(if s.active {
                    cosmic::theme::Container::Card
                } else {
                    cosmic::theme::Container::Background
                })
                .width(176)
                .padding(10);
            tabs = tabs.push(
                w::mouse_area(tab).on_release(Msg::Overview(Input::Target(s.handle.clone()))),
            );
        }
        let list = self.visible(app);
        let (cols, width, ph) = self.geometry(list.len());
        let mut grid = w::column([]).spacing(14);
        if list.is_empty() {
            grid = grid.push(w::text::title3("当前工作区暂无窗口"));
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
                        .class(cosmic::theme::Container::Card),
                );
            }
            grid = grid.push(row);
        }
        let strip = w::scrollable(tabs).direction(iced::widget::scrollable::Direction::Horizontal(
            Default::default(),
        ));
        let content = w::column([])
            .align_x(Alignment::Center)
            .padding(18)
            .spacing(24)
            .push(strip)
            .push(w::scrollable(grid).height(Length::Fill));
        w::mouse_area(
            w::container(content)
                .class(cosmic::theme::Container::custom(|theme| {
                    let mut color = iced::Color::from(theme.cosmic().background(false).base);
                    color.a = 0.97;
                    iced::widget::container::Style {
                        background: Some(color.into()),
                        border: iced::Border {
                            radius: 20.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_release(Msg::Overview(Input::Reset))
        .into()
    }
}
impl App {
    pub(super) fn board(&mut self) -> Effect {
        if self.overview.is_some() || self.session.is_some() {
            return self.hide();
        }
        let Some((out, size)) = self
            .outputs
            .iter()
            .find(|(out, _)| {
                self.windows
                    .first()
                    .is_some_and(|win| win.info.output.contains(out))
            })
            .or(self.outputs.first())
            .cloned()
        else {
            return Task::none();
        };
        let id = Id::unique();
        self.overview = Some(Board {
            id,
            out: out.clone(),
            size,
            drag: None,
        });
        self.captures();
        let show = cosmic::surface::surface_task::<Msg>(
            cosmic::surface::action::simple_layer_shell::<Msg>(
                Default::default,
                move || SctkLayerSurfaceSettings {
                    id,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    namespace: "dam-overview".into(),
                    layer: Layer::Overlay,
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
        );
        Task::batch([show, self.refresh_icons()])
    }
    pub(super) fn overview_input(&mut self, input: Input) -> Effect {
        let Some(b) = self.overview.as_ref() else {
            return Task::none();
        };
        match input {
            Input::Change(c) => self.send(Cmd::Change(c)),
            Input::Grab(h) => self.overview.as_mut().unwrap().drag = Some(h),
            Input::Reset => self.overview.as_mut().unwrap().drag = None,
            Input::Step(back) => {
                let spaces = b.spaces(self);
                if let Some(idx) = spaces.iter().position(|s| s.active) {
                    let n = switcher::cycle(idx, spaces.len(), back);
                    self.send(Cmd::Change(Change::Switch(spaces[n].handle.clone())))
                }
            }
            Input::Confirm => {
                if let Some(w) = b.visible(self).first() {
                    self.send(Cmd::ActivateToplevel(w.handle.clone()));
                    return self.hide();
                }
            }
            Input::Release(h) => {
                if b.drag.as_ref() == Some(&h) {
                    self.send(Cmd::ActivateToplevel(h));
                    return self.hide();
                }
            }
            Input::Target(id) => {
                let change = if let Some(h) = &b.drag {
                    Change::Move(h.clone(), id, b.out.clone())
                } else {
                    Change::Switch(id)
                };
                self.send(Cmd::Change(change));
                self.overview.as_mut().unwrap().drag = None;
            }
        }
        Task::none()
    }
}
