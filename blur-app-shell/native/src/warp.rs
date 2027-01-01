// SPDX-License-Identifier: GPL-3.0-only
//! Back Warp's transparent corner pixels only when the compositor requested
//! a square window. Coordinates are surface-local, independent of output scale.
use super::*;
use std::{collections::VecDeque, io::Write};

pub const ID: &str = "dev.warp.warp";
const EDGE: u32 = 9;
type Size = (u32, u32);

#[derive(Default)]
pub(super) struct Corners {
    latest: Option<Size>,
    pending: VecDeque<(u32, Option<Size>)>,
    pub(super) acknowledged: Option<Size>,
    shown: Option<Size>,
    tiles: Vec<(u32, u32)>,
}

impl Corners {
    pub(super) fn configure(&mut self, b: &[u8]) -> Result<()> {
        let size = (get(b, 8)?, get(b, 12)?);
        let len = get(b, 16)? as usize;
        let states = b.get(20..20 + len).context("short xdg configure")?;
        self.latest = states
            .as_chunks::<4>()
            .0
            .iter()
            .any(|v| matches!(u32::from_ne_bytes(*v), 1 | 2))
            .then_some(size);
        Ok(())
    }
    pub(super) fn serial(&mut self, serial: u32) {
        if self.pending.len() == 64 {
            self.pending.pop_front();
        }
        self.pending.push_back((serial, self.latest));
    }
    pub(super) fn ack(&mut self, serial: u32) {
        if let Some(index) = self.pending.iter().position(|p| p.0 == serial) {
            self.acknowledged = self.pending[index].1;
            self.pending.drain(..=index);
        }
    }
    pub(super) fn hide(&mut self, up: &mut Buffer) {
        for (tile, sub) in self.tiles.drain(..) {
            up.send(sub, 0, &[]);
            up.send(tile, 0, &[]);
        }
        self.shown = None;
    }
}

impl Relay {
    fn corner_buffer(&mut self) -> Result<u32> {
        if self.pixel != 0 {
            return Ok(self.pixel);
        }
        let mut file = tempfile::tempfile()?;
        file.write_all(&0xff183f48u32.to_ne_bytes().repeat((EDGE * EDGE) as usize))?;
        let pool = self.objects.new_id(None, "wl_shm_pool")?;
        self.pixel = self.objects.new_id(None, "wl_buffer")?;
        self.up.fds.push_back(file.into());
        self.up.send(self.shm, 0, &[pool, EDGE * EDGE * 4]);
        self.up
            .send(pool, 0, &[self.pixel, 0, EDGE, EDGE, EDGE * 4, 0]);
        self.up.send(pool, 1, &[]);
        Ok(self.pixel)
    }
    pub(super) fn corners(&mut self, surface: u32) -> Result<()> {
        let Some(w) = self.windows.get_mut(&surface) else {
            return Ok(());
        };
        let next = w
            .corners
            .acknowledged
            .filter(|&(x, y)| w.app == ID && w.startup.attached && x >= 2 * EDGE && y >= 2 * EDGE);
        if w.corners.shown == next
            || self.compositor == 0
            || self.shm == 0
            || self.subcompositor == 0
        {
            return Ok(());
        }
        if self.trace {
            eprintln!("native-blur: warp corners {next:?}");
        }
        let Some((width, height)) = next else {
            w.corners.hide(&mut self.up);
            return Ok(());
        };
        let Ok(pixel) = self.corner_buffer() else {
            return Ok(());
        };
        let c = &mut self.windows.get_mut(&surface).unwrap().corners;
        if c.tiles.is_empty() {
            let empty = self.objects.new_id(None, "wl_region")?;
            self.up.send(self.compositor, 1, &[empty]);
            for _ in 0..4 {
                let tile = self.objects.new_id(None, "wl_surface")?;
                let sub = self.objects.new_id(None, "wl_subsurface")?;
                self.up.send(self.compositor, 0, &[tile]);
                self.up.send(self.subcompositor, 1, &[sub, tile, surface]);
                self.up.send(sub, 3, &[surface]);
                self.up.send(tile, 5, &[empty]);
                self.up.send(tile, 1, &[pixel, 0, 0]);
                self.up.send(tile, 2, &[0, 0, EDGE, EDGE]);
                self.up.send(tile, 6, &[]);
                c.tiles.push((tile, sub));
            }
            self.up.send(empty, 0, &[]);
        }
        for (i, &(_, sub)) in c.tiles.iter().enumerate() {
            self.up.send(
                sub,
                1,
                &[
                    if i & 1 == 0 { 0 } else { width - EDGE },
                    if i & 2 == 0 { 0 } else { height - EDGE },
                ],
            );
        }
        c.shown = next;
        Ok(())
    }
}

#[test]
fn square_only_for_confirmed_warp_windows() {
    let mut r = Relay::new(Rules::new(), false).unwrap();
    r.compositor = 3;
    r.subcompositor = 4;
    r.shm = 5;
    let mut w = Effect {
        app: ID.into(),
        ..Default::default()
    };
    w.startup.attached = true;
    w.corners
        .configure(&message(6, 0, &[1000, 700, 4, 1]))
        .unwrap();
    w.corners.serial(8);
    r.windows.insert(33, w);
    r.corners(33).unwrap();
    assert!(r.windows[&33].corners.tiles.is_empty());
    r.windows.get_mut(&33).unwrap().corners.ack(8);
    r.corners(33).unwrap();
    assert_eq!(r.windows[&33].corners.tiles.len(), 4);
    assert_eq!(r.up.fds.len(), 1);
    let count = r.up.bytes.len();
    r.corners(33).unwrap();
    assert_eq!(r.up.bytes.len(), count);
    for (state, expected) in [(2, 4), (4, 0), (1, 4)] {
        let w = r.windows.get_mut(&33).unwrap();
        w.corners
            .configure(&message(6, 0, &[980, 600, 4, state]))
            .unwrap();
        w.corners.serial(10);
        w.corners.ack(10);
        r.corners(33).unwrap();
        assert_eq!(r.windows[&33].corners.tiles.len(), expected);
    }
    r.windows.get_mut(&33).unwrap().app = "other".into();
    r.corners(33).unwrap();
    assert!(r.windows[&33].corners.tiles.is_empty());
}
