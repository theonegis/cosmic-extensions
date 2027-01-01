// SPDX-License-Identifier: GPL-3.0-only
//! Commit Overview's changing regions on the live layer surface, even on a
//! static empty workspace where the renderer has no new buffer to present.
use super::AppData;
use cosmic::cctk::wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    backend::ObjectId,
    delegate_noop,
    globals::GlobalList,
    protocol::{wl_compositor::WlCompositor, wl_region::WlRegion, wl_surface::WlSurface},
};
use cosmic::iced::{self, Rectangle, window::raw_window_handle::RawWindowHandle};
use std::sync::{Arc, Mutex};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{
        Capability, Event, ExtBackgroundEffectManagerV1 as Manager,
    },
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1 as Effect,
};

#[derive(Clone, Debug)]
pub struct Glass {
    manager: Manager,
    compositor: WlCompositor,
    queue: QueueHandle<AppData>,
}

#[derive(Default)]
pub struct Surface {
    effect: Option<Effect>,
    last: Vec<Rectangle>,
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(effect) = self.effect.take() {
            effect.destroy();
        }
    }
}

impl Glass {
    pub(super) fn bind(globals: &GlobalList, queue: &QueueHandle<AppData>) {
        if let Ok(compositor) = globals.bind::<WlCompositor, _, _>(queue, 1..=1, ()) {
            let _ = globals.bind::<Manager, _, _>(queue, 1..=1, compositor);
        }
    }

    pub fn apply(
        &self,
        id: iced::window::Id,
        state: Arc<Mutex<Surface>>,
        rects: Vec<Rectangle>,
    ) -> crate::Effect {
        let glass = self.clone();
        iced::window::run_with_handle(id, move |handle| {
            let RawWindowHandle::Wayland(raw) = handle.as_raw() else {
                return;
            };
            let Some(backend) = glass.manager.backend().upgrade() else {
                return;
            };
            // SAFETY: iced holds the live window for this callback. The surface
            // proxy is borrowed only here, on the shared iced/CCTK connection.
            let Ok(object) = (unsafe {
                ObjectId::from_ptr(WlSurface::interface(), raw.surface.as_ptr().cast())
            }) else {
                return;
            };
            let Ok(surface) = WlSurface::from_id(&Connection::from_backend(backend), object) else {
                return;
            };
            let mut state = state.lock().unwrap();
            if rects == state.last {
                return;
            }
            let effect = state.effect.get_or_insert_with(|| {
                glass
                    .manager
                    .get_background_effect(&surface, &glass.queue, ())
            });
            let region = glass.compositor.create_region(&glass.queue, ());
            for r in &rects {
                region.add(
                    r.x.round() as i32,
                    r.y.round() as i32,
                    r.width.round() as i32,
                    r.height.round() as i32,
                );
            }
            effect.set_blur_region(Some(&region));
            region.destroy();
            surface.commit();
            state.last = rects;
        })
        .discard()
    }
}

impl Dispatch<Manager, WlCompositor> for AppData {
    fn event(
        state: &mut Self,
        manager: &Manager,
        event: Event,
        compositor: &WlCompositor,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let Event::Capabilities {
            flags: WEnum::Value(flags),
        } = event
        {
            state.send_event(super::Event::Glass(flags.contains(Capability::Blur).then(
                || Glass {
                    manager: manager.clone(),
                    compositor: compositor.clone(),
                    queue: queue.clone(),
                },
            )));
        }
    }
}

delegate_noop!(AppData: ignore WlCompositor);
delegate_noop!(AppData: ignore WlRegion);
delegate_noop!(AppData: ignore Effect);
