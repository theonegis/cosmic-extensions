// Shared by the panel forecast and desktop widgets. Absolute wall time
// includes suspend. A discontinuous clock change wakes us to recompute.
use cosmic::iced::{
    futures::{SinkExt, Stream, StreamExt},
    stream,
};
use inotify::{EventMask, Inotify, WatchMask};
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    path::{Path, PathBuf},
    time::Duration,
};

async fn wait(at: i64) -> io::Result<()> {
    // SAFETY: timerfd_create returns a fresh descriptor on success. The
    // one-shot specification lives until timerfd_settime returns.
    let raw = unsafe {
        libc::timerfd_create(libc::CLOCK_REALTIME, libc::TFD_NONBLOCK | libc::TFD_CLOEXEC)
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let spec = libc::itimerspec {
        it_interval: libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        },
        it_value: libc::timespec {
            tv_sec: at.max(1),
            tv_nsec: 0,
        },
    };
    let flags = libc::TFD_TIMER_ABSTIME | libc::TFD_TIMER_CANCEL_ON_SET;
    if unsafe { libc::timerfd_settime(fd.as_raw_fd(), flags, &spec, std::ptr::null_mut()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let timer = tokio::io::unix::AsyncFd::new(fd)?;
    let _ready = timer.readable().await?;
    Ok(())
}

pub fn alarm(&at: &i64) -> impl Stream<Item = ()> + use<> {
    stream::channel(
        1,
        move |mut out: cosmic::iced::futures::channel::mpsc::Sender<()>| async move {
            loop {
                if wait(at).await.is_err() {
                    // Only used if the platform cannot create a wall-clock timer.
                    tokio::time::sleep(Duration::from_secs(
                        at.saturating_sub(now()).clamp(1, 900) as u64
                    ))
                    .await;
                }
                if out.send(()).await.is_err() || now() >= at {
                    break;
                }
            }
        },
    )
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

// Watch parent directories, not file inodes: both writers publish by rename.
// While the configuration directory is absent, watch its parent for creation.
fn changes(root: &Path) -> io::Result<impl Stream<Item = io::Result<()>> + use<>> {
    let watcher = Inotify::init()?;
    let mask = WatchMask::CLOSE_WRITE
        | WatchMask::MOVED_TO
        | WatchMask::CREATE
        | WatchMask::DELETE
        | WatchMask::MOVED_FROM
        | WatchMask::MOVE_SELF
        | WatchMask::DELETE_SELF;
    let zone = watcher.watches().add("/etc", mask)?;
    let parent = watcher.watches().add(root, mask)?;
    let cities = match watcher.watches().add(root.join("cosmic-weather"), mask) {
        Ok(w) => Some(w),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    Ok(watcher
        .into_event_stream([0u8; 4096])?
        .filter_map(move |res| {
            let relevant = match res {
                Err(e) => Some(Err(e)),
                Ok(e) => {
                    let name = e.name.as_deref();
                    let hit = name.is_none()
                        || (e.wd == zone && name == Some("localtime".as_ref()))
                        || (e.wd == parent && name == Some("cosmic-weather".as_ref()))
                        || (Some(&e.wd) == cities.as_ref()
                            && name == Some("cities.json".as_ref())
                            && !e.mask.contains(EventMask::CREATE));
                    hit.then_some(Ok(()))
                }
            };
            std::future::ready(relevant)
        }))
}

pub fn files(root: &PathBuf) -> impl Stream<Item = ()> + use<> {
    let root = root.clone();
    stream::channel(
        1,
        move |mut out: cosmic::iced::futures::channel::mpsc::Sender<()>| async move {
            loop {
                if let Ok(events) = changes(&root) {
                    // Subscribe first, then reconcile. This also closes the race
                    // between an atomic replacement and reinstalling the watch.
                    if out.send(()).await.is_err() {
                        return;
                    }
                    tokio::pin!(events);
                    if matches!(events.next().await, Some(Ok(()))) {
                        continue;
                    }
                }
                tokio::time::sleep(Duration::from_secs(30)).await;
                if out.send(()).await.is_err() {
                    return;
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn clock_and_atomic_replacement() {
        tokio::time::timeout(Duration::from_secs(1), wait(now() - 1))
            .await
            .unwrap()
            .unwrap();
        let root = std::env::temp_dir().join(format!("weather-events-{}", std::process::id()));
        let dir = root.join("cosmic-weather");
        std::fs::create_dir_all(&dir).unwrap();
        let events = changes(&root).unwrap();
        tokio::pin!(events);
        std::fs::write(dir.join("stage"), "{}").unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(30), events.next())
                .await
                .is_err()
        );
        std::fs::rename(dir.join("stage"), dir.join("cities.json")).unwrap();
        tokio::time::timeout(Duration::from_secs(1), events.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
