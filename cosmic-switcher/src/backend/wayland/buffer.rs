use cctk::screencopy::{Formats, Rect};
use cctk::wayland_client::protocol::{wl_buffer, wl_shm, wl_shm_pool};
use cctk::wayland_client::{Connection, Dispatch, QueueHandle};
use cosmic::cctk;
use cosmic::iced::platform_specific::shell::subsurface_widget::{
    BufferSource, Dmabuf, Plane, Shmbuf,
};
use std::os::fd::AsFd;
use std::sync::Arc;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1;

use super::AppData;
use crate::utils;

pub struct Buffer {
    pub backing: Arc<BufferSource>,
    pub buffer: wl_buffer::WlBuffer,
    pub buffer_damage: Vec<Rect>,
    corners: Option<memmap2::MmapMut>,
    pub size: (u32, u32),
    #[cfg(feature = "no-subsurfaces")]
    pub mmap: memmap2::Mmap,
}

impl AppData {
    fn create_shm_buffer(&self, format: wl_shm::Format, (width, height): (u32, u32)) -> Buffer {
        let fd = utils::create_memfile().unwrap(); // XXX?
        rustix::fs::ftruncate(&fd, width as u64 * height as u64 * 4).unwrap();

        let pool = self.shm_state.wl_shm().create_pool(
            fd.as_fd(),
            width as i32 * height as i32 * 4,
            &self.qh,
            (),
        );

        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            width as i32 * 4,
            format,
            &self.qh,
            (),
        );

        pool.destroy();

        #[cfg(feature = "no-subsurfaces")]
        let mmap = unsafe { memmap2::Mmap::map(&fd).unwrap() };

        let full_damage = vec![Rect {
            x: 0,
            y: 0,
            width: width as i32,
            height: height as i32,
        }];

        let corners = if !self.capture_filter.frames.is_empty() {
            // This private memfd is written only between the screencopy Ready
            // event and presentation. Reuse is gated by wl_buffer.release.
            unsafe { memmap2::MmapMut::map_mut(&fd) }.ok()
        } else {
            None
        };
        Buffer {
            corners,
            backing: Arc::new(
                Shmbuf {
                    fd,
                    offset: 0,
                    width: width as i32,
                    height: height as i32,
                    stride: width as i32 * 4,
                    format,
                }
                .into(),
            ),
            buffer,
            buffer_damage: full_damage,
            #[cfg(feature = "no-subsurfaces")]
            mmap,
            size: (width, height),
        }
    }

    #[cfg(not(feature = "force-shm-screencopy"))]
    fn create_gbm_buffer(
        &mut self,
        format: u32,
        modifiers: &[u64],
        (width, height): (u32, u32),
        needs_linear: bool,
        drm_dev: Option<u64>,
    ) -> anyhow::Result<Option<Buffer>> {
        let Some(feedback) = self.dmabuf_feedback.as_ref() else {
            return Ok(None);
        };
        let drm_dev = drm_dev.unwrap_or(feedback.main_device());
        if let Some(vulkan) = &mut self.vulkan
            && let Ok(Some(name)) = vulkan.device_name(drm_dev)
        {
            // TODO Workaround: force shm on Meteor/Arrow/Lunar/Tiger Lake
            if name.contains("TGL")
                || name.contains("MTL")
                || name.contains("ARL")
                || name.contains("LNL")
            {
                return Ok(None);
            }
        }
        let Some((_dev_path, gbm)) = self.gbm_devices.gbm_device(drm_dev)? else {
            return Ok(None);
        };

        let modifiers = modifiers
            .iter()
            .map(|modifier| gbm::Modifier::from(*modifier))
            .filter(|modifier| !needs_linear || *modifier == gbm::Modifier::Linear)
            .collect::<Vec<_>>();

        if modifiers.is_empty() {
            return Ok(None);
        };
        let gbm_format = gbm::Format::try_from(format)?;
        //dbg!(format, modifiers);
        let bo = if !modifiers.iter().all(|x| *x == gbm::Modifier::Invalid) {
            gbm.create_buffer_object_with_modifiers::<()>(
                width,
                height,
                gbm_format,
                modifiers.iter().copied(),
            )?
        } else {
            // TODO make sure this isn't used across different GPUs
            gbm.create_buffer_object::<()>(
                width,
                height,
                gbm_format,
                gbm::BufferObjectFlags::empty(),
            )?
        };

        let mut planes = Vec::new();

        let params = self.dmabuf_state.create_params(&self.qh)?;
        let modifier = bo.modifier();
        for i in 0..bo.plane_count() as i32 {
            let plane_fd = bo.fd_for_plane(i)?;
            let plane_offset = bo.offset(i);
            let plane_stride = bo.stride_for_plane(i);
            params.add(
                plane_fd.as_fd(),
                i as u32,
                plane_offset,
                plane_stride,
                modifier.into(),
            );
            planes.push(Plane {
                fd: plane_fd,
                plane_idx: i as u32,
                offset: plane_offset,
                stride: plane_stride,
            });
        }
        let buffer = params
            .create_immed(
                width as i32,
                height as i32,
                format,
                zwp_linux_buffer_params_v1::Flags::empty(),
                &self.qh,
            )
            .0;

        let full_damage = vec![Rect {
            x: 0,
            y: 0,
            width: width as i32,
            height: height as i32,
        }];

        Ok(Some(Buffer {
            corners: None,
            backing: Arc::new(
                Dmabuf {
                    width: width as i32,
                    height: height as i32,
                    planes,
                    format,
                    modifier: modifier.into(),
                }
                .into(),
            ),
            buffer,
            buffer_damage: full_damage,
            size: (width, height),
        }))
    }

    pub fn create_buffer(&mut self, formats: &Formats) -> Buffer {
        // XXX Handle other formats?
        let format = wl_shm::Format::Abgr8888;

        if !self.capture_filter.frames.is_empty() && formats.shm_formats.contains(&format) {
            return self.create_shm_buffer(format, formats.buffer_size);
        }
        #[cfg(not(feature = "force-shm-screencopy"))]
        if let Some((_, modifiers)) = formats
            .dmabuf_formats
            .iter()
            .find(|(f, _)| *f == u32::from(format))
        {
            match self.create_gbm_buffer(
                u32::from(format),
                modifiers,
                formats.buffer_size,
                false,
                formats.dmabuf_device,
            ) {
                Ok(Some(buffer)) => {
                    return buffer;
                }
                Ok(None) => {}
                Err(err) => log::error!("Failed to create gbm buffer: {}", err),
            }
        }

        // Fallback to shm buffer
        // Assume format is already known to be valid
        assert!(formats.shm_formats.contains(&format));
        self.create_shm_buffer(format, formats.buffer_size)
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for AppData {
    fn event(
        _app_data: &mut Self,
        _buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_buffer::Event::Release => {}
            _ => unreachable!(),
        }
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for AppData {
    fn event(
        _app_data: &mut Self,
        _shm: &wl_shm_pool::WlShmPool,
        _event: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

// Mask just four small corner squares. Present the original wl_buffer without
// waiting on texture uploads, and tell screencopy which pixels we changed.
impl Buffer {
    pub fn round(&mut self, frame: cosmic::iced::Size) {
        let Some(pixels) = self.corners.as_mut() else {
            return;
        };
        let (w, h) = self.size;
        let source = cosmic::iced::Size::new(w as f32, h as f32);
        let size = crate::view::preview_size(
            frame,
            source,
            cctk::wayland_client::protocol::wl_output::Transform::Normal,
        );
        let radius = 12. * source.width / size.width;
        let side = mask(pixels, w, h, radius);
        for x in [0, w - side] {
            for y in [0, h - side] {
                self.buffer_damage.push(Rect {
                    x: x as i32,
                    y: y as i32,
                    width: side as i32,
                    height: side as i32,
                });
            }
        }
    }
}
fn mask(pixels: &mut [u8], w: u32, h: u32, radius: f32) -> u32 {
    let r = radius.min((w.min(h) / 2) as f32);
    let side = r.ceil() as u32;
    for y in 0..side {
        for x in 0..side {
            let dist = (r - x as f32 - 0.5).hypot(r - y as f32 - 0.5);
            let alpha = (r + 0.5 - dist).clamp(0., 1.);
            if alpha >= 1. {
                break;
            }
            for row in [y, h - 1 - y] {
                for col in [x, w - 1 - x] {
                    let pos = 4 * (row as usize * w as usize + col as usize);
                    for channel in &mut pixels[pos..pos + 4] {
                        *channel = (*channel as f32 * alpha).round() as u8;
                    }
                }
            }
        }
    }
    side
}
#[test]
fn masks_only_four_corners() {
    let mut pixels = [255u8; 32 * 40 * 4];
    mask(&mut pixels, 32, 40, 12.);
    for i in [0, 31, 32 * 39, 32 * 40 - 1] {
        assert_eq!(&pixels[i * 4..i * 4 + 4], &[0; 4]);
    }
    assert_eq!(&pixels[12 * 4..20 * 4], &[255; 32]);
    assert_eq!(mask(&mut pixels, 1, 1, 12.), 0);
}
