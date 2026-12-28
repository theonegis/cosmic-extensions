use cctk::workspace::{WorkspaceHandler, WorkspaceState};
use cosmic::cctk;

use super::AppData;

impl WorkspaceHandler for AppData {
    fn workspace_state(&mut self) -> &mut WorkspaceState {
        &mut self.workspace_state
    }

    fn done(&mut self) {}
}

cctk::delegate_workspace!(AppData);
