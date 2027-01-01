// History is session-only. Never log data, record the primary selection or ingest
// the clipboard that was already present when recording was enabled.
use super::Action;
use cosmic::iced::core::image::Handle;
use cosmic::iced::{
    futures::{SinkExt, Stream, channel::mpsc::Sender},
    stream,
};
use std::sync::Arc;
use std::{
    fmt,
    os::{fd::AsFd, unix::net::UnixStream},
    process::Stdio,
    sync::Mutex,
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, unix::AsyncFd};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self as device, ExtDataControlDeviceV1 as Device},
    ext_data_control_manager_v1::ExtDataControlManagerV1 as Manager,
    ext_data_control_offer_v1::{self as offer, ExtDataControlOfferV1 as Offer},
};

const LIMIT: usize = 12 * 1024 * 1024;
const HISTORY_LIMIT: usize = 32 * 1024 * 1024;
#[derive(Clone)]
pub struct Clip {
    mime: String,
    bytes: Arc<[u8]>,
    pub preview: String,
    pub thumbnail: Option<Handle>,
    pub icon: &'static str,
}
impl fmt::Debug for Clip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<clipboard>")
    }
}
pub(super) fn decode(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}
fn thumb(bytes: &[u8]) -> Option<Handle> {
    let image = decode(bytes)?.thumbnail(64, 64).to_rgba8();
    Some(Handle::from_rgba(
        image.width(),
        image.height(),
        image.into_raw(),
    ))
}
fn clip(mut mime: String, mut bytes: Vec<u8>) -> Option<Clip> {
    if bytes.is_empty() || bytes.len() > LIMIT {
        return None;
    }
    let mut thumbnail = None;
    let kind = mime.to_ascii_lowercase();
    let (preview, icon) = if matches!(
        kind.as_str(),
        "text/uri-list" | "x-special/gnome-copied-files"
    ) {
        // Never replay a destructive cut operation. Retain references only.
        let text = std::str::from_utf8(&bytes).ok()?;
        let uris: Vec<_> = text
            .lines()
            .filter(|line| {
                !line.is_empty() && !line.starts_with('#') && !matches!(*line, "copy" | "cut")
            })
            .collect();
        if uris
            .iter()
            .any(|s| !s.contains(':') || s.contains(['\r', '\0']))
        {
            return None;
        }
        let name = uris.first()?.trim_end_matches('/').rsplit('/').next()?;
        let label = percent_encoding::percent_decode_str(name)
            .decode_utf8_lossy()
            .chars()
            .take(80)
            .collect::<String>();
        let preview = if uris.len() > 1 {
            format!("{label} 等 {} 项", uris.len())
        } else {
            label
        };
        mime = "text/uri-list".into();
        bytes = format!("{}\r\n", uris.join("\r\n")).into_bytes();
        (preview, "folder-symbolic")
    } else if kind.starts_with("text/") || kind == "utf8_string" {
        let value = std::str::from_utf8(&bytes).ok()?;
        if value.trim().is_empty() || value.contains('\0') {
            return None;
        }
        mime = "text/plain;charset=utf-8".into();
        (
            value
                .chars()
                .take(180)
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            "edit-paste-symbolic",
        )
    } else {
        if matches!(kind.as_str(), "image/png" | "image/jpeg") {
            thumbnail = thumb(&bytes)
        }
        let format = kind.split('/').nth(1)?.to_ascii_uppercase();
        (
            format!("{format}  ·  {}", super::data::bytes(bytes.len() as u64)),
            if kind.starts_with("image/") {
                "image-x-generic-symbolic"
            } else {
                "text-x-generic-symbolic"
            },
        )
    };
    Some(Clip {
        mime,
        bytes: bytes.into(),
        preview,
        thumbnail,
        icon,
    })
}
pub fn remember(list: &mut Vec<Clip>, clip: Clip) {
    list.retain(|c| c.mime != clip.mime || c.bytes != clip.bytes);
    list.insert(0, clip);
    let mut used = 0;
    list.truncate(20);
    list.retain(|c| {
        used += c.bytes.len();
        used <= HISTORY_LIMIT
    });
}
#[derive(Default)]
struct Formats {
    best: Option<(u8, String)>,
    sensitive: bool,
}
impl Formats {
    fn add(&mut self, name: String) {
        let normalized = name.to_ascii_lowercase().replace(' ', "");
        if [
            "password",
            "sensitive",
            "secret",
            "ignore",
            "concealed",
            "transient",
            "keepass",
            "1password",
        ]
        .iter()
        .any(|tag| normalized.contains(tag))
        {
            self.sensitive = true
        }
        let priority = match normalized.as_str() {
            "text/uri-list" => 0,
            "x-special/gnome-copied-files" => 1,
            "image/png" => 2,
            "image/jpeg" | "image/bmp" | "image/webp" | "image/gif" | "image/tiff"
            | "application/pdf" => 3,
            "text/plain;charset=utf-8" => 4,
            "text/plain" | "utf8_string" => 5,
            _ => return,
        };
        if self.best.as_ref().is_none_or(|(p, _)| priority < *p) {
            self.best = Some((priority, name))
        }
    }
}
#[derive(Default)]
struct Listener {
    ready: bool,
    finished: bool,
    reads: Vec<(String, UnixStream)>,
}
delegate_noop!(Listener: ignore WlSeat);
delegate_noop!(Listener: ignore Manager);
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Listener {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<Offer, Mutex<Formats>> for Listener {
    fn event(
        _: &mut Self,
        _: &Offer,
        event: offer::Event,
        formats: &Mutex<Formats>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let offer::Event::Offer { mime_type } = event {
            formats.lock().unwrap().add(mime_type)
        }
    }
}
impl Dispatch<Device, ()> for Listener {
    event_created_child!(Listener,Device,[0=>(Offer,Mutex::new(Formats::default()))]);
    fn event(
        me: &mut Self,
        _: &Device,
        event: device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            device::Event::Selection { id } => {
                if let Some(offer) = id {
                    if me.ready
                        && me.reads.len() < 20
                        && let Some(data) = offer.data::<Mutex<Formats>>()
                    {
                        let types = data.lock().unwrap();
                        if !types.sensitive
                            && let Some((_, mime)) = types.best.as_ref()
                            && let Ok((rx, tx)) = UnixStream::pair()
                        {
                            offer.receive(mime.clone(), tx.as_fd());
                            me.reads.push((mime.clone(), rx))
                        }
                    }
                    offer.destroy()
                }
                me.ready = true;
            }
            device::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
            device::Event::Finished => me.finished = true,
            _ => (),
        }
    }
}
async fn run(out: &mut Sender<Action>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let conn = Connection::connect_to_env()?;
    let (registry, mut queue) = registry_queue_init::<Listener>(&conn)?;
    let q = queue.handle();
    let seat: WlSeat = registry.bind(&q, 1..=1, ())?;
    let manager: Manager = registry.bind(&q, 1..=1, ())?;
    let _device = manager.get_data_device(&seat, &q, ());
    let socket = AsyncFd::new(conn.as_fd().try_clone_to_owned()?)?;
    let mut listener = Listener::default();
    loop {
        queue.dispatch_pending(&mut listener)?;
        if listener.finished {
            return Err("seat unavailable".into());
        }
        queue.flush()?;
        for (mime, file) in listener.reads.drain(..) {
            file.set_nonblocking(true)?;
            let mut stream = tokio::net::UnixStream::from_std(file)?.take((LIMIT + 1) as u64);
            let mut value = Vec::new();
            if let Ok(Ok(n)) =
                tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut value)).await
                && n <= LIMIT
                && let Some(item) = tokio::task::spawn_blocking(move || clip(mime, value)).await?
            {
                out.send(Action::Captured(item)).await?;
            }
        }
        socket.readable().await?.clear_ready();
        if let Some(guard) = queue.prepare_read() {
            guard.read()?;
        }
    }
}
pub fn watch() -> impl Stream<Item = Action> {
    stream::channel(1, async move |mut out| {
        if run(&mut out).await.is_err() {
            let _ = out.send(Action::Unavailable).await;
        }
    })
}
pub async fn restore(item: Clip) -> Action {
    // Pass bytes on stdin, never in argv or through a shell.
    let copy = async {
        let mut child = tokio::process::Command::new("wl-copy")
            .args(["--type", item.mime.as_str()])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(&item.bytes).await.ok()?;
        child.wait().await.ok()?.success().then_some(())
    };
    Action::Feedback(
        if matches!(
            tokio::time::timeout(Duration::from_secs(2), copy).await,
            Ok(Some(()))
        ) {
            "已复制"
        } else {
            "复制失败"
        },
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limited_and_redacted() {
        let mut items = vec![];
        let plain = |i: i32| clip("text/plain".into(), i.to_string().into_bytes()).unwrap();
        for i in 0..25 {
            remember(&mut items, plain(i))
        }
        remember(&mut items, plain(12));
        assert_eq!(items.len(), 20);
        assert_eq!(items[0].preview, "12");
        assert!(!format!("{items:?}").contains("12"));
        let mut f = Formats::default();
        f.add("text/plain".into());
        f.add("image/png".into());
        assert_eq!(f.best.as_ref().unwrap().1, "image/png");
        f.add("x-kde-passwordManagerHint".into());
        assert!(f.sensitive);
        assert!(clip("image/png".into(), vec![0; LIMIT + 1]).is_none());
    }
    #[test]
    fn files_recall_as_copies() {
        let c = clip(
            "x-special/gnome-copied-files".into(),
            b"cut\nfile:///dir/a%20b\nfile:///dir/c".to_vec(),
        )
        .unwrap();
        assert_eq!(c.preview, "a b 等 2 项");
        assert_eq!(c.mime, "text/uri-list");
        assert_eq!(&*c.bytes, b"file:///dir/a%20b\r\nfile:///dir/c\r\n");
    }
}
