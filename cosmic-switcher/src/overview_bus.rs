// SPDX-License-Identifier: GPL-3.0-only
//! Optional compatibility route for clients using COSMIC's Show / Hide API.
use super::*;
use iced::futures::channel::mpsc;
use zbus::Connection as Bus;

const NAME: &str = "com.system76.CosmicWorkspaces";
const PATH: &str = "/com/system76/CosmicWorkspaces";
struct Overview(mpsc::UnboundedSender<bool>);

#[zbus::interface(name = "com.system76.CosmicWorkspaces")]
impl Overview {
    fn show(&self) {
        let _ = self.0.unbounded_send(true);
    }
    fn hide(&self) {
        let _ = self.0.unbounded_send(false);
    }
    #[zbus(signal)]
    async fn shown(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn hidden(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
}

pub fn connect(app: &mut App, conn: Bus) -> Effect {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
        return Task::none();
    };
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    if !home.join(".local/lib/cosmic-shell-kit/overview").is_file()
        || config.join("disable-cosmic-icon-fix").exists()
        || config.join("cosmic-stock-core").exists()
    {
        return Task::none();
    }
    let (tx, rx) = mpsc::unbounded();
    app.overview_bus = Some(conn.clone());
    tokio::spawn(async move {
        if let Err(err) = register(conn, tx).await {
            log::warn!("workspace bus unavailable: {err}");
        }
    });
    Task::run(rx, |visible| cosmic::Action::App(Msg::Visibility(visible)))
}
async fn register(conn: Bus, tx: mpsc::UnboundedSender<bool>) -> zbus::Result<()> {
    conn.object_server().at(PATH, Overview(tx)).await?;
    conn.request_name(NAME).await
}
pub fn notify(app: &App, shown: bool) {
    if let Some(conn) = app.overview_bus.clone() {
        tokio::spawn(async move {
            let name = if shown { "Shown" } else { "Hidden" };
            let _ = conn.emit_signal(None::<&str>, PATH, NAME, name, &()).await;
        });
    }
}
