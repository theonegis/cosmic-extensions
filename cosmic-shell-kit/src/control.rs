// SPDX-License-Identifier: GPL-3.0-only
use crate::{Mode, Msg, network, power};
use cosmic::{
    iced::futures::{
        Stream,
        channel::mpsc::{UnboundedSender, unbounded},
    },
    widget::{self as w, text},
};
use std::time::Duration;
pub type Tx = UnboundedSender<Msg>;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

include!(concat!(env!("OUT_DIR"), "/tabler.rs"));
pub(crate) use topbar_icon as art;
pub fn panel(
    title: &'static str,
    error: Option<&'static str>,
) -> w::Column<'static, Msg, cosmic::Theme> {
    w::column([])
        .width(cosmic::iced::Length::Fill)
        .spacing(14)
        .padding(16)
        .push(text::title3(title))
        .push_maybe(error.map(text::body))
}
pub fn network_events() -> impl Stream<Item = Msg> {
    watch(Mode::Network)
}
pub fn power_events() -> impl Stream<Item = Msg> {
    watch(Mode::Battery)
}
fn watch(mode: Mode) -> impl Stream<Item = Msg> {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(async move {
            while !tx.is_closed() {
                let result = match mode {
                    Mode::Network => network::run(tx.clone()).await,
                    _ => power::run(tx.clone()).await,
                };
                if result.is_ok() {
                    break;
                }
                let _ = tx.unbounded_send(Msg::Failure(Some("服务暂不可用，正在重新连接")));
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    });
    rx
}
