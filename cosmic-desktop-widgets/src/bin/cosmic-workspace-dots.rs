// SPDX-License-Identifier: GPL-3.0-only
//! COSMIC panel client for the compositor's ext-workspace protocol.
use cosmic::{
    Element, Theme,
    app::{Core, Task},
    cctk::{
        self,
        sctk::{
            self,
            output::{OutputHandler, OutputState},
            registry::{ProvidesRegistryState, RegistryState},
        },
        wayland_client::{
            Connection, Proxy, QueueHandle, globals::registry_queue_init,
            protocol::wl_output::WlOutput,
        },
        wayland_protocols::ext::workspace::v1::client::{
            ext_workspace_handle_v1::{ExtWorkspaceHandleV1, State},
            ext_workspace_manager_v1::ExtWorkspaceManagerV1,
        },
        workspace::{WorkspaceHandler, WorkspaceState},
    },
    iced::{
        self, Color, Subscription,
        futures::channel::mpsc::{self, UnboundedSender},
        widget::{button, row},
    },
    widget::{Space, container},
};
use std::{
    env,
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
};

#[derive(Clone, Debug)]
struct Dot {
    handle: ExtWorkspaceHandleV1,
    active: bool,
}
#[derive(Clone, Debug)]
enum Message {
    Refresh(Vec<Dot>, ExtWorkspaceManagerV1, Connection),
    Activate(ExtWorkspaceHandleV1),
}
struct Desktop {
    registry: RegistryState,
    outputs: OutputState,
    workspaces: WorkspaceState,
    connection: Connection,
    panel: String,
    tx: UnboundedSender<Message>,
}
impl Desktop {
    fn refresh(&self) {
        let Ok(manager) = self.workspaces.workspace_manager().get() else {
            return;
        };
        let mut groups = self.workspaces.workspace_groups();
        let group = if self.panel.is_empty() {
            groups.next()
        } else {
            groups.find(|g| {
                g.outputs.iter().any(|o| {
                    self.outputs.info(o).and_then(|i| i.name).as_ref() == Some(&self.panel)
                })
            })
        };
        let mut list = self
            .workspaces
            .workspaces()
            .filter(|w| {
                !w.state.contains(State::Hidden)
                    && group.is_some_and(|g| g.workspaces.contains(&w.handle))
            })
            .collect::<Vec<_>>();
        list.sort_by(|a, b| a.coordinates.cmp(&b.coordinates));
        let dots = list
            .into_iter()
            .map(|w| Dot {
                handle: w.handle.clone(),
                active: w.state.contains(State::Active),
            })
            .collect();
        let _ = self.tx.unbounded_send(Message::Refresh(
            dots,
            manager.clone(),
            self.connection.clone(),
        ));
    }
}
impl WorkspaceHandler for Desktop {
    fn workspace_state(&mut self) -> &mut WorkspaceState {
        &mut self.workspaces
    }
    fn done(&mut self) {
        self.refresh();
    }
}
impl ProvidesRegistryState for Desktop {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    sctk::registry_handlers!(OutputState);
}
impl OutputHandler for Desktop {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.refresh();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.refresh();
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.refresh();
    }
}
cctk::delegate_workspace!(Desktop);
sctk::delegate_registry!(Desktop);
sctk::delegate_output!(Desktop);

fn connect() -> Result<Connection, Box<dyn std::error::Error>> {
    // The panel's ordinary socket is for rendering only. Use the separate
    // host socket passed by X-HostWaylandDisplay for workspace requests.
    if let Ok(raw) = env::var("X_PRIVILEGED_WAYLAND_SOCKET") {
        let fd = raw.parse::<i32>()?;
        if fd < 3 {
            return Err("invalid workspace socket".into());
        }
        // SAFETY: COSMIC transfers this additional Unix socket to the applet.
        // It is consumed once at startup, independently of WAYLAND_SOCKET.
        let socket = UnixStream::from(unsafe { OwnedFd::from_raw_fd(fd) });
        return Ok(Connection::from_socket(socket)?);
    }
    Ok(Connection::connect_to_env()?)
}
fn listen(tx: UnboundedSender<Message>, check: bool) -> Result<(), Box<dyn std::error::Error>> {
    let connection = if check {
        Connection::connect_to_env()?
    } else {
        connect()?
    };
    let (globals, mut queue) = registry_queue_init::<Desktop>(&connection)?;
    let handle = queue.handle();
    let registry = RegistryState::new(&globals);
    let mut desktop = Desktop {
        outputs: OutputState::new(&globals, &handle),
        workspaces: WorkspaceState::new(&registry, &handle),
        registry,
        connection,
        panel: env::var("COSMIC_PANEL_OUTPUT").unwrap_or_default(),
        tx,
    };
    if check {
        for _ in 0..3 {
            queue.roundtrip(&mut desktop)?;
        }
        desktop.refresh();
        return Ok(());
    }
    while !desktop.tx.is_closed() {
        queue.blocking_dispatch(&mut desktop)?;
    }
    Ok(())
}
fn subscribe() -> mpsc::UnboundedReceiver<Message> {
    let (tx, rx) = mpsc::unbounded();
    std::thread::spawn(move || {
        if let Err(e) = listen(tx, false) {
            eprintln!("COSMIC workspaces: {e}");
        }
    });
    rx
}
struct Dots {
    core: Core,
    dots: Vec<Dot>,
    server: Option<(ExtWorkspaceManagerV1, Connection)>,
}
impl cosmic::Application for Dots {
    type Message = Message;
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    const APP_ID: &'static str = "local.cosmic.WorkspaceDots";
    fn core(&self) -> &Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
    fn init(core: Core, _: ()) -> (Self, Task<Message>) {
        (
            Self {
                core,
                dots: vec![],
                server: None,
            },
            Task::none(),
        )
    }
    fn subscription(&self) -> Subscription<Message> {
        Subscription::run(subscribe)
    }
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh(dots, manager, conn) => {
                self.dots = dots;
                self.server = Some((manager, conn));
            }
            Message::Activate(handle) => {
                if let Some((manager, conn)) = &self.server
                    && handle.is_alive()
                    && self.dots.iter().any(|d| d.handle == handle && !d.active)
                {
                    handle.activate();
                    manager.commit();
                    if let Err(e) = conn.flush() {
                        eprintln!("Workspace activation: {e}");
                    }
                }
            }
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Message> {
        let applet = &self.core.applet;
        let height = (applet.suggested_size(true).0 + 2 * applet.suggested_padding(true).1) as f32;
        let mut bar = row![].height(height).align_y(iced::Alignment::Center);
        let mut total_width = 4.;
        for dot in &self.dots {
            let active = dot.active;
            let width = if active { 24. } else { 8. };
            let pill = container(Space::new()).width(width).height(8.).class(
                cosmic::theme::Container::custom(move |theme| {
                    let mut ink: Color = theme.current_container().component.on.into();
                    if !active {
                        ink.a *= 0.52;
                    }
                    iced::widget::container::Style {
                        background: Some(ink.into()),
                        border: iced::Border {
                            radius: 4.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }),
            );
            total_width += width + 10.;
            let hit = container(pill).center_x(width + 10.).center_y(height);
            bar = bar.push(
                button(hit)
                    .padding(0)
                    .on_press(Message::Activate(dot.handle.clone()))
                    .class(cosmic::theme::iced::Button::Custom(Box::new(
                        |theme: &Theme, state| {
                            let hover =
                                matches!(state, button::Status::Hovered | button::Status::Pressed);
                            button::Style {
                                background: hover.then(|| {
                                    iced::Background::Color(
                                        theme.current_container().component.hover.into(),
                                    )
                                }),
                                border: iced::Border {
                                    radius: 9.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }
                        },
                    ))),
            );
        }
        applet
            .autosize_window(bar.padding([0, 2]).width(total_width))
            .limits(iced::Limits::NONE.width(total_width).height(height))
            .into()
    }
    fn style(&self) -> Option<iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if env::args().nth(1).as_deref() == Some("--check") {
        let (tx, mut rx) = mpsc::unbounded();
        listen(tx, true)?;
        let mut last = vec![];
        while let Ok(Message::Refresh(dots, _, _)) = rx.try_recv() {
            last = dots;
        }
        let active = last
            .iter()
            .position(|d| d.active)
            .ok_or("No active workspace")?
            + 1;
        println!("Current workspace: {active} / {}", last.len());
        return Ok(());
    }
    Ok(cosmic::applet::run::<Dots>(())?)
}
