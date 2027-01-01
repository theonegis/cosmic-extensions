// Artwork is untrusted metadata. Only keep a bounded thumbnail in memory.
use super::{Action, clips};
use base64::{Engine, engine::general_purpose::STANDARD};
use cosmic::iced::{
    core::image::Handle,
    futures::{Stream, stream},
};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    process::{Command, Stdio},
    sync::Arc,
};
use url::Url;

const MAX: usize = 4 * 1024 * 1024;
fn read(uri: &str) -> Option<Vec<u8>> {
    if let Some(data) = uri.strip_prefix("data:image/") {
        let (kind, encoded) = data.split_once(";base64,")?;
        if !matches!(kind, "png" | "jpeg" | "webp") || encoded.len() > MAX * 4 / 3 {
            return None;
        }
        return STANDARD.decode(encoded).ok();
    }
    if uri.len() > 8192 {
        return None;
    }
    let mut url = Url::parse(uri).ok()?;
    url.set_fragment(None);
    if url.as_str().contains(['"', '\\', '\r', '\n']) {
        return None;
    }
    match url.scheme() {
        "file" => {
            let path = url.to_file_path().ok()?;
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
                .open(path)
                .ok()?;
            let info = file.metadata().ok()?;
            if !info.is_file() || info.len() > MAX as u64 {
                return None;
            }
            let mut buf = Vec::new();
            file.take(MAX as u64).read_to_end(&mut buf).ok()?;
            Some(buf)
        }
        // No redirects, credentials, literal IPs or custom ports. Pass the
        // normalized URL on stdin so signed query strings stay out of argv.
        "https"
            if url
                .domain()
                .is_some_and(|d| d.contains('.') && !d.ends_with(".local"))
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none() =>
        {
            let mut child = Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--silent",
                    "--fail",
                    "--globoff",
                    "--proto",
                    "=https",
                    "--max-time",
                    "5",
                    "--max-filesize",
                    &MAX.to_string(),
                    "--config",
                    "-",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .ok()?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = writeln!(stdin, "url = \"{url}\"");
            }
            let mut bytes = Vec::new();
            let result = child
                .stdout
                .take()?
                .take(MAX as u64 + 1)
                .read_to_end(&mut bytes);
            if result.is_err() || bytes.len() > MAX {
                let _ = child.kill();
            }
            (child.wait().ok()?.success() && result.is_ok() && bytes.len() <= MAX).then_some(bytes)
        }
        _ => None,
    }
}
fn load(uri: &str) -> Option<Handle> {
    let image =
        clips::decode(&read(uri)?)?.resize_to_fill(192, 192, image::imageops::FilterType::Triangle);
    Some(Handle::from_rgba(192, 192, image.to_rgba8().into_raw()))
}
pub fn watch(uri: &Arc<str>) -> impl Stream<Item = Action> + use<> {
    let uri = uri.clone();
    stream::once(async move {
        let key = uri.clone();
        let handle = tokio::task::spawn_blocking(move || load(&key))
            .await
            .ok()
            .flatten();
        Action::Cover(uri, handle)
    })
}

#[test]
fn reject_unsupported_or_invalid_art() {
    for uri in [
        "http://example.org/album.png",
        "file:///dev/null",
        "https://127.0.0.1/a",
        "https://user:pass@example.com/x",
        "data:image/svg+xml;base64,QQ==",
        "data:image/png;base64,!!",
    ] {
        assert!(read(uri).is_none());
    }
    assert!(load("data:image/jpeg;base64,QQ==").is_none());
}
