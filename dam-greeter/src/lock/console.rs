// SPDX-License-Identifier: GPL-3.0-only
//! A wall broadcast can leave text under the compositor until Plymouth takes over.
use std::{
    fs::OpenOptions,
    io::Write,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
};

// Linux UAPI: linux/kd.h and linux/vt.h. Query only, never switch VTs or modes.
const KDGETMODE: libc::c_ulong = 0x4b3b;
const KD_GRAPHICS: libc::c_int = 1;
const VT_GETSTATE: libc::c_ulong = 0x5603;

fn matches_vt(session: u32, device: u32, active: u16, mode: libc::c_int) -> bool {
    (1..=63).contains(&session)
        && u32::from(active) == session
        && u64::from(device) == libc::makedev(4, session)
        && mode == KD_GRAPHICS
}

pub(super) async fn watch(manager: &zbus::Proxy<'_>, session: &zbus::Proxy<'_>) {
    use cosmic::iced::futures::StreamExt;
    let Ok(vt @ 1..=63) = session.get_property::<u32>("VTNr").await else {
        return;
    };
    let Ok(mut shutdown) = manager.receive_signal("PrepareForShutdown").await else {
        return;
    };
    while let Some(event) = shutdown.next().await {
        if matches!(event.body().deserialize::<bool>(), Ok(true)) {
            clear_graphics_text(vt);
        }
    }
}

fn clear_graphics_text(vt: u32) {
    // Only our controlling terminal. No fallback to /dev/console or another seat.
    let Ok(mut tty) = OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open("/dev/tty")
    else {
        return;
    };
    let fd = tty.as_raw_fd();
    let mut device = 0_u32;
    let mut state = [0_u16; 3]; // struct vt_stat: active, signal, state
    let mut mode = 0_i32;
    // SAFETY: the file stays open and each output matches the ioctl's ABI.
    let foreground = unsafe {
        libc::tcgetpgrp(fd) == libc::getpgrp()
            && libc::ioctl(fd, libc::TIOCGDEV, &mut device) == 0
            && libc::ioctl(fd, VT_GETSTATE, state.as_mut_ptr()) == 0
            && libc::ioctl(fd, KDGETMODE, &mut mode) == 0
    };
    if foreground && matches_vt(vt, device, state[0], mode) {
        // Erase the visible text page and home the cursor. Preserve scrollback.
        let _ = tty.write_all(b"\x1b[2J\x1b[H");
    }
}

#[test]
fn only_the_current_graphical_vt_is_eligible() {
    let tty = libc::makedev(4, 3) as u32;
    assert!(matches_vt(3, tty, 3, KD_GRAPHICS));
    assert!(!matches_vt(3, tty, 3, 0));
    assert!(!matches_vt(3, tty, 2, KD_GRAPHICS));
    assert!(!matches_vt(2, tty, 2, KD_GRAPHICS));
    assert!(!matches_vt(3, libc::makedev(136, 3) as u32, 3, KD_GRAPHICS));
    assert!(!matches_vt(0, libc::makedev(4, 0) as u32, 0, KD_GRAPHICS));
}
