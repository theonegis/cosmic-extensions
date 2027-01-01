// SPDX-License-Identifier: GPL-3.0-only
mod model;
mod service;
mod view;
use cosmic::{
    Element,
    app::{Core, Settings, Task},
    iced::{
        self, Limits, Subscription, runtime::platform_specific::wayland::CornerRadius, window::Id,
    },
    surface::{
        self,
        action::{LiveSettings, simple_layer_shell},
    },
};
use iced::platform_specific::shell::commands::{
    activation,
    layer_surface::{Anchor, KeyboardInteractivity, Layer, destroy_layer_surface},
};
use iced::runtime::platform_specific::wayland::layer_surface::{
    IcedMargin, SctkLayerSurfaceSettings,
};
use model::{Banner, Corner, Policy};
use service::{Request, Tx};
use std::{
    os::unix::net::UnixStream,
    sync::{Arc, Mutex},
};

static INHERITED: Mutex<Option<UnixStream>> = Mutex::new(None);
pub fn run() -> iced::Result {
    *INHERITED.lock().unwrap() = service::inherited();
    cosmic::app::run::<App>(
        Settings::default()
            .no_main_window(true)
            .exit_on_close(false)
            .antialiasing(true)
            .debug(false),
        (),
    )
}
fn events() -> impl iced::futures::Stream<Item = Message> {
    service::events(INHERITED.lock().unwrap().take())
}
#[derive(Debug, Clone)]
pub enum Message {
    Ready(Tx),
    Render(Policy, Vec<Arc<Banner>>),
    Click(u32, String),
    Dismiss(u32),
    Activate(u32, u64, String),
    Token(u32, u64, String, Option<String>),
    Link(String),
}
struct Window {
    id: Id,
    card: Arc<Banner>,
    anchor: Anchor,
    layer: Layer,
    margin_top: i32,
    margin_bottom: i32,
    height: u32,
    overflow: bool,
}
struct App {
    core: Core,
    windows: Vec<Window>,
    tx: Option<Tx>,
}
fn anchor(corner: Corner) -> Anchor {
    use Corner::*;
    match corner {
        Top => Anchor::TOP,
        Bottom => Anchor::BOTTOM,
        Right => Anchor::RIGHT,
        Left => Anchor::LEFT,
        TopRight => Anchor::TOP | Anchor::RIGHT,
        TopLeft => Anchor::TOP | Anchor::LEFT,
        BottomRight => Anchor::BOTTOM | Anchor::RIGHT,
        BottomLeft => Anchor::BOTTOM | Anchor::LEFT,
    }
}
impl App {
    fn render(&mut self, policy: Policy, mut cards: Vec<Arc<Banner>>) -> Task<Message> {
        let mut old = std::mem::take(&mut self.windows);
        let mut tasks = vec![];
        let mut offset = 12;
        let anchor = anchor(policy.corner);
        cards.sort_by_key(|card| !policy.overlay(card));
        let renderer = cosmic::Renderer::new(cosmic::font::default(), iced::Pixels(14.));
        let measured: Vec<_> = cards
            .into_iter()
            .map(|card| {
                let natural = view::height(&card, &renderer);
                (
                    card,
                    natural.min(view::MAX_HEIGHT),
                    natural > view::MAX_HEIGHT,
                )
            })
            .collect();
        let total = measured
            .iter()
            .map(|(_, height, _)| *height as i32 + 8)
            .sum::<i32>();
        for (card, height, overflow) in measured {
            let layer = if policy.overlay(&card) {
                Layer::Overlay
            } else {
                Layer::Top
            };
            let mut margin = IcedMargin {
                top: 12,
                bottom: 12,
                left: 12,
                right: 12,
            };
            if anchor.contains(Anchor::BOTTOM) {
                margin.bottom = offset;
            } else if anchor.contains(Anchor::TOP) {
                margin.top = offset;
            } else {
                margin.top = 2 * (offset - 12) + height as i32 - total + 8;
                margin.bottom = 0;
            }
            // Reuse a surface for replacements and progress changes. Never
            // place an invisible, input-catching layer over the desktop.
            let id = if let Some(i) = old.iter().position(|w| {
                w.layer == layer
                    && w.anchor == anchor
                    && w.margin_top == margin.top
                    && w.margin_bottom == margin.bottom
                    && w.height == height
            }) {
                old.swap_remove(i).id
            } else {
                let id = Id::unique();
                tasks.push(surface::surface_task::<Message>(simple_layer_shell::<
                    Message,
                >(
                    || LiveSettings {
                        padding: Some(Default::default()),
                        blur: Some(cosmic::theme::active().cosmic().frosted_system_interface),
                        corners: Some(CornerRadius {
                            top_left: view::RADIUS,
                            top_right: view::RADIUS,
                            bottom_left: view::RADIUS,
                            bottom_right: view::RADIUS,
                        }),
                    },
                    move || SctkLayerSurfaceSettings {
                        id,
                        layer,
                        anchor,
                        margin,
                        namespace: "notifications".into(),
                        exclusive_zone: 0,
                        keyboard_interactivity: KeyboardInteractivity::None,
                        size: Some((Some(view::WIDTH), Some(height))),
                        size_limits: Limits::NONE,
                        ..Default::default()
                    },
                    None::<fn() -> Element<'static, cosmic::Action<Message>>>,
                )));
                id
            };
            self.windows.push(Window {
                id,
                card,
                anchor,
                layer,
                margin_top: margin.top,
                margin_bottom: margin.bottom,
                height,
                overflow,
            });
            offset += height as i32 + 8;
        }
        Task::batch(
            old.into_iter()
                .map(|w| destroy_layer_surface(w.id))
                .chain(tasks),
        )
    }
    fn send(&self, req: Request) {
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(req);
        }
    }
}
impl cosmic::Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Message = Message;
    type Flags = ();
    const APP_ID: &'static str = "local.cosmic.ShellKit.Notifications";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(mut core: Core, _: ()) -> (Self, Task<Message>) {
        core.set_auto_blur(Default::default());
        (
            Self {
                core,
                windows: vec![],
                tx: None,
            },
            Task::none(),
        )
    }
    fn subscription(&self) -> Subscription<Message> {
        Subscription::run(events)
    }
    fn view(&self) -> Element<'_, Message> {
        cosmic::widget::Space::new().into()
    }
    fn view_window(&self, id: Id) -> Element<'_, Message> {
        self.windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| view::card(&w.card, w.overflow))
            .unwrap_or_else(|| self.view())
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Ready(tx) => self.tx = Some(tx),
            Message::Render(policy, cards) => return self.render(policy, cards),
            Message::Dismiss(id) => self.send(Request::Close(id, 2)),
            Message::Click(id, key) => self.send(Request::Invoke(id, key)),
            Message::Activate(id, seq, key) => {
                let window = self
                    .windows
                    .iter()
                    .find(|w| w.card.serial == seq)
                    .map(|w| w.id);
                return activation::request_token(Some(Self::APP_ID.into()), window).map(
                    move |token| cosmic::Action::App(Message::Token(id, seq, key.clone(), token)),
                );
            }
            Message::Token(id, seq, key, token) => {
                self.send(Request::Activated(id, seq, key, token))
            }
            Message::Link(url) => crate::launch("/usr/bin/xdg-open", &[&url]),
        }
        Task::none()
    }
}
