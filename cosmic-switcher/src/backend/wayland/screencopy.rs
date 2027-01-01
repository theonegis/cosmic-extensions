use cosmic::cctk::screencopy::{
    CaptureFrame, CaptureOptions, CaptureSession, CaptureSource, FailureReason, Formats, Frame,
    ScreencopyFrameData, ScreencopyFrameDataExt, ScreencopyHandler, ScreencopySessionData,
    ScreencopySessionDataExt, ScreencopyState,
};
use cosmic::cctk::wayland_client::{Connection, QueueHandle, WEnum};
use cosmic::cctk::{self};
use cosmic::iced::platform_specific::shell::subsurface_widget::{
    SubsurfaceBuffer, SubsurfaceBufferRelease,
};
use std::array;
use std::sync::{Arc, Weak};

use super::{AppData, Buffer, Capture, CaptureImage, Event};

// Number of buffers to swap between
const BUFFER_COUNT: usize = 2;

pub struct ScreencopySession {
    formats: Option<Formats>,
    // swapchain buffers
    buffers: Option<[Buffer; BUFFER_COUNT]>,
    session: CaptureSession,
    // Future signaled when buffer is signaled.
    // if triple buffer is used, will need more than one.
    release: Option<SubsurfaceBufferRelease>,
}

impl ScreencopySession {
    pub fn new(
        capture: &Arc<Capture>,
        screencopy_state: &ScreencopyState,
        qh: &QueueHandle<AppData>,
    ) -> Option<Self> {
        let udata = SessionData {
            session_data: Default::default(),
            capture: Arc::downgrade(capture),
        };

        let session = screencopy_state
            .capturer()
            .create_session(&capture.source, CaptureOptions::empty(), qh, udata)
            .map_err(|e| log::warn!("capture unavailable: {e:?}"))
            .ok()?;

        Some(Self {
            formats: None,
            buffers: None,
            session,
            release: None,
        })
    }

    fn attach_buffer_and_commit(&mut self, qh: &QueueHandle<AppData>) {
        let Some(back) = self.buffers.as_ref().map(|x| &x[1]) else {
            return;
        };

        self.session
            .capture(&back.buffer, &back.buffer_damage, qh, FrameData::default());
    }
}

pub struct SessionData {
    session_data: ScreencopySessionData,
    // Weak reference so session can be destroyed when all strong references
    // are dropped.
    pub capture: Weak<Capture>,
}

impl ScreencopySessionDataExt for SessionData {
    fn screencopy_session_data(&self) -> &ScreencopySessionData {
        &self.session_data
    }
}

#[derive(Default)]
struct FrameData {
    frame_data: ScreencopyFrameData,
}

impl ScreencopyFrameDataExt for FrameData {
    fn screencopy_frame_data(&self) -> &ScreencopyFrameData {
        &self.frame_data
    }
}

impl AppData {
    pub(super) fn request_frame(&self, origin: CaptureSession) {
        let Some(capture) = Capture::for_session(&origin) else {
            return;
        };
        let mut current = capture.session.lock().unwrap();
        // A delayed release may belong to a previously closed overlay.
        if let Some(active) = current.as_mut().filter(|s| s.session == origin) {
            active.attach_buffer_and_commit(&self.qh);
        }
    }
}

impl ScreencopyHandler for AppData {
    fn screencopy_state(&mut self) -> &mut ScreencopyState {
        &mut self.screencopy_state
    }

    fn init_done(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        session: &CaptureSession,
        formats: &Formats,
    ) {
        let Some(capture) = Capture::for_session(session) else {
            return;
        };
        let mut current = capture.session.lock().unwrap();
        let Some(session) = current.as_mut().filter(|s| &s.session == session) else {
            return;
        };

        session.formats = Some(formats.clone());

        // Create new buffer if none, then start capturing
        if session.buffers.is_none() {
            session.buffers = Some(array::from_fn(|_| self.create_buffer(formats)));
            session.attach_buffer_and_commit(&self.qh);
        }
    }

    fn ready(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        capture_frame: &CaptureFrame,
        frame: Frame,
    ) {
        let Some(origin) = capture_frame.session::<FrameData>() else {
            return;
        };
        let Some(capture) = Capture::for_session(&origin) else {
            return;
        };
        let mut current = capture.session.lock().unwrap();
        let Some(session) = current.as_mut().filter(|s| s.session == origin) else {
            return;
        };

        if session.buffers.is_none() {
            log::error!("No capture buffers?");
            return;
        }

        // swap buffers
        session.buffers.as_mut().unwrap().rotate_left(1);

        // Waiting can finish immediately, before the current Wayland callback
        // returns. Only signal the event loop here, even for the first frame.
        let next_frame = self.next_frame.clone();
        let release = session.release.take();
        self.thread_pool.spawn_ok(async move {
            if let Some(release) = release {
                release.await;
            }
            let _ = next_frame.send(origin);
        });

        // Clear `buffer_damage` for front buffer; accumulate for other buffers.
        session.buffers.as_mut().unwrap()[0].buffer_damage.clear();
        for buffer in &mut session.buffers.as_mut().unwrap()[1..] {
            buffer.buffer_damage.extend_from_slice(&frame.damage);
        }

        if let CaptureSource::Toplevel(h) = &capture.source
            && let Some(&size) = self.capture_filter.frames.get(h)
            && matches!(
                frame.transform,
                WEnum::Value(cctk::wayland_client::protocol::wl_output::Transform::Normal)
            )
        {
            session.buffers.as_mut().unwrap()[0].round(size);
        }
        let front = &session.buffers.as_ref().unwrap()[0];
        let (buffer, release) = SubsurfaceBuffer::new(front.backing.clone());
        session.release = Some(release);
        let image = CaptureImage {
            wl_buffer: buffer,
            width: front.size.0,
            height: front.size.1,
            transform: match frame.transform {
                WEnum::Value(value) => value,
                WEnum::Unknown(value) => panic!("invalid capture transform: {}", value),
            },
            #[cfg(feature = "no-subsurfaces")]
            image: cosmic::widget::image::Handle::from_rgba(
                front.size.0,
                front.size.1,
                front.mmap.to_vec(),
            ),
        };
        match &capture.source {
            CaptureSource::Toplevel(toplevel) => {
                let info = self
                    .toplevel_info_state
                    .toplevels()
                    .find(|info| info.foreign_toplevel == *toplevel);
                if let Some(info) = info {
                    self.send_event(Event::ToplevelCapture(info.foreign_toplevel.clone(), image))
                }
            }
            CaptureSource::Workspace(id) => {
                self.send_event(Event::WorkspaceCapture(id.clone(), image))
            }
            CaptureSource::Output(_) => {}
        };
    }

    fn failed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        capture_frame: &CaptureFrame,
        reason: WEnum<FailureReason>,
    ) {
        let Some(origin) = capture_frame.session::<FrameData>() else {
            return;
        };
        let Some(capture) = Capture::for_session(&origin) else {
            return;
        };
        let mut current = capture.session.lock().unwrap();
        let Some(session) = current.as_mut().filter(|s| s.session == origin) else {
            return;
        };
        if reason == WEnum::Value(FailureReason::BufferConstraints) {
            // Re-allocate buffers, then trigger another capture
            log::info!("buffer constraint failure; re-allocating");
            if let Some(formats) = &session.formats {
                session.buffers = Some(array::from_fn(|_| self.create_buffer(formats)));
            }
            let _ = self.next_frame.send(origin);
        } else {
            // TODO
            if reason == WEnum::Value(FailureReason::Stopped) {
                log::info!("Screencopy frame capture stopped");
            } else {
                log::error!("Screencopy failed: {:?}", reason);
            }
            current.take();
        }
    }

    fn stopped(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, session: &CaptureSession) {
        if let Some(capture) = Capture::for_session(session) {
            capture
                .session
                .lock()
                .unwrap()
                .take_if(|s| &s.session == session);
        }
    }
}

cctk::delegate_screencopy!(AppData);
