use cctk::workspace::{WorkspaceHandler, WorkspaceState};
use cosmic::cctk;

use super::AppData;

impl WorkspaceHandler for AppData {
    fn workspace_state(&mut self) -> &mut WorkspaceState {
        &mut self.workspace_state
    }

    fn done(&mut self) {
        use cctk::wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::State;
        let mut list = vec![];
        for group in self.workspace_state.workspace_groups() {
            let mut spaces = self
                .workspace_state
                .workspaces()
                .filter(|w| {
                    group.workspaces.contains(&w.handle) && !w.state.contains(State::Hidden)
                })
                .collect::<Vec<_>>();
            spaces.sort_by_key(|w| &w.coordinates);
            for (index, w) in spaces.into_iter().enumerate() {
                list.push(crate::overview::Space {
                    handle: w.handle.clone(),
                    active: w.state.contains(State::Active),
                    pinned: w.cosmic_state.contains(cosmic_space::State::Pinned),
                    index: index + 1,
                    outputs: group.outputs.clone(),
                });
            }
        }
        use super::CaptureSource;
        self.captures.borrow_mut().retain(|src,_| !matches!(src,CaptureSource::Workspace(id) if !list.iter().any(|w|w.handle==*id)));
        for space in &list {
            self.add_capture_source(CaptureSource::Workspace(space.handle.clone()));
        }
        self.send_event(super::Event::Spaces(list));
    }
}

cctk::delegate_workspace!(AppData);

use crate::overview::Change;
use cctk::{
    cosmic_protocols::workspace::v2::client::zcosmic_workspace_handle_v2 as cosmic_space,
    wayland_client::Proxy,
};
impl AppData {
    pub(super) fn change(&mut self, change: Change) {
        let Ok(manager) = self.workspace_state.workspace_manager().get() else {
            return;
        };
        match change {
            Change::Switch(id) if id.is_alive() => {
                id.activate();
                manager.commit()
            }
            Change::Reorder(id, target, after)
                if id != target && id.is_alive() && target.is_alive() =>
            {
                if let Some(ext) = self
                    .workspace_state
                    .workspace_info(&id)
                    .and_then(|w| w.cosmic_handle.as_ref())
                    && ext.version()
                        >= cosmic_space::REQ_MOVE_BEFORE_SINCE
                            .max(cosmic_space::REQ_MOVE_AFTER_SINCE)
                {
                    if after {
                        ext.move_after(&target, 0)
                    } else {
                        ext.move_before(&target, 0)
                    }
                    manager.commit();
                }
            }
            Change::Pin(id) => {
                if let Some(w) = self.workspace_state.workspace_info(&id)
                    && let Some(ext) = w.cosmic_handle.as_ref()
                    && ext.version() >= cosmic_space::REQ_PIN_SINCE
                {
                    if w.cosmic_state.contains(cosmic_space::State::Pinned) {
                        ext.unpin()
                    } else {
                        ext.pin()
                    }
                    manager.commit();
                }
            }
            Change::Close(h) => {
                if let Some(m) = &self.toplevel_manager_state
                    && let Some(t) = self
                        .toplevel_info_state
                        .info(&h)
                        .and_then(|t| t.cosmic_toplevel.as_ref())
                {
                    m.manager.close(t)
                }
            }
            Change::Move(h, id, out) => {
                if let Some(m) = &self.toplevel_manager_state
                    && m.manager.version() >= 2
                    && id.is_alive()
                    && out.is_alive()
                    && let Some(t) = self
                        .toplevel_info_state
                        .info(&h)
                        .and_then(|t| t.cosmic_toplevel.as_ref())
                {
                    m.manager.move_to_ext_workspace(t, &id, &out)
                }
            }
            _ => (),
        }
    }
}
