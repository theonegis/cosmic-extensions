// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only
use cosmic::cctk::wayland_client::protocol::wl_output;
use cosmic::iced::platform_specific::shell::subsurface_widget::SubsurfaceBuffer;
mod wayland;
use crate::overview::SpaceId;
pub use cosmic::cctk::toplevel_info::ToplevelInfo;
pub use wayland::{glass, subscription};
pub use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1 as Handle;
#[derive(Default, Debug, Clone, PartialEq)]
pub struct CaptureFilter {
    pub windows: Vec<Handle>,
    pub workspaces: Vec<SpaceId>,
    pub frames: std::collections::HashMap<Handle, cosmic::iced::Size>,
}

#[derive(Clone, Debug)]
pub struct CaptureImage {
    pub width: u32,
    pub height: u32,
    pub wl_buffer: SubsurfaceBuffer,
    pub transform: wl_output::Transform,
    #[cfg(feature = "no-subsurfaces")]
    pub image: cosmic::widget::image::Handle,
}

#[derive(Clone, Debug)]
pub enum Event {
    Glass(Option<glass::Glass>),
    Spaces(Vec<crate::overview::Space>),
    CmdSender(calloop::channel::Sender<Cmd>),
    Ready,
    NewToplevel(Handle, ToplevelInfo),
    UpdateToplevel(Handle, ToplevelInfo),
    CloseToplevel(Handle),
    WorkspaceCapture(SpaceId, CaptureImage),
    ToplevelCapture(Handle, CaptureImage),
}

#[derive(Debug)]
pub enum Cmd {
    Change(crate::overview::Change),
    CaptureFilter(CaptureFilter),
    ActivateToplevel(Handle),
    Maximize(Handle),
}
