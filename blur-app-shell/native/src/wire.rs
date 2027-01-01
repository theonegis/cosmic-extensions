// SPDX-License-Identifier: GPL-3.0-only
//! Local Wayland transport. Bytes and file descriptors are two ordered streams.
//! Limit buffering in both directions, including when a client stops reading.
use anyhow::{Result, bail, ensure};
use nix::{
    errno::Errno,
    poll::PollFlags,
    sys::socket::{ControlMessage, ControlMessageOwned, MsgFlags, recvmsg, sendmsg},
};
use std::{
    collections::VecDeque,
    io::{IoSlice, IoSliceMut},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
};

pub fn get(b: &[u8], off: usize) -> Result<u32> {
    ensure!(off + 4 <= b.len(), "short Wayland message");
    Ok(u32::from_ne_bytes(b[off..off + 4].try_into().unwrap()))
}
pub fn set(b: &mut [u8], off: usize, id: u32) {
    b[off..off + 4].copy_from_slice(&id.to_ne_bytes())
}
pub fn string(b: &[u8], off: usize) -> Result<&str> {
    let len = get(b, off)? as usize;
    ensure!(
        len > 0 && off + 4 + len <= b.len() && b[off + 3 + len] == 0,
        "invalid protocol string"
    );
    Ok(std::str::from_utf8(&b[off + 4..off + 3 + len])?)
}
pub fn message(id: u32, op: u16, args: &[u32]) -> Vec<u8> {
    [id, ((8 + 4 * args.len()) as u32) << 16 | u32::from(op)]
        .iter()
        .chain(args)
        .flat_map(|n| n.to_ne_bytes())
        .collect()
}
#[derive(Default)]
pub struct Buffer {
    pub bytes: Vec<u8>,
    pub fds: VecDeque<OwnedFd>,
}
impl Buffer {
    pub fn room(&self) -> bool {
        self.bytes.len() < 1024 * 1024 && self.fds.len() < 256
    }
    pub fn want(&self, read: bool) -> PollFlags {
        let mut flags = PollFlags::empty();
        flags.set(PollFlags::POLLIN, read);
        flags.set(PollFlags::POLLOUT, !self.bytes.is_empty());
        flags
    }
    pub fn read(&mut self, s: &UnixStream) -> Result<bool> {
        let mut bytes = [0u8; 65536];
        let mut ancillary = nix::cmsg_space!([i32; 253]);
        let mut iov = [IoSliceMut::new(&mut bytes)];
        let r = match recvmsg::<()>(
            s.as_raw_fd(),
            &mut iov,
            Some(&mut ancillary),
            MsgFlags::MSG_CMSG_CLOEXEC,
        ) {
            Ok(r) => r,
            Err(Errno::EAGAIN | Errno::EINTR) => return Ok(true),
            Err(e) => return Err(e.into()),
        };
        for c in r.cmsgs()? {
            if let ControlMessageOwned::ScmRights(fds) = c {
                // Each SCM_RIGHTS descriptor is newly owned by this process.
                self.fds.extend(
                    fds.into_iter()
                        .map(|fd| unsafe { OwnedFd::from_raw_fd(fd) }),
                );
            }
        }
        ensure!(self.fds.len() <= 512, "descriptor backlog");
        let n = r.bytes;
        self.bytes.extend_from_slice(&bytes[..n]);
        Ok(n != 0)
    }
    pub fn flush(&mut self, s: &UnixStream) -> Result<()> {
        while !self.bytes.is_empty() {
            let fds: Vec<_> = self.fds.iter().take(28).map(AsRawFd::as_raw_fd).collect();
            let ctl = [ControlMessage::ScmRights(&fds)];
            // Reserve at least one byte per remaining FD for later sendmsg calls.
            let end = self.bytes.len() - (self.fds.len() - fds.len());
            let iov = [IoSlice::new(&self.bytes[..end])];
            match sendmsg::<()>(
                s.as_raw_fd(),
                &iov,
                if fds.is_empty() { &[] } else { &ctl },
                MsgFlags::MSG_NOSIGNAL,
                None,
            ) {
                Ok(0) => bail!("disconnected"),
                Ok(n) => {
                    self.fds.drain(..fds.len());
                    self.bytes.drain(..n);
                }
                Err(Errno::EAGAIN) => break,
                Err(Errno::EINTR) => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    pub fn send(&mut self, id: u32, op: u16, args: &[u32]) {
        self.bytes.extend(message(id, op, args))
    }
}
