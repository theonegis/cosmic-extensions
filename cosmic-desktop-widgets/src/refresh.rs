use cosmic::iced::{
    Rectangle, Renderer,
    futures::{SinkExt, Stream},
    stream,
    widget::canvas::{Cache, Frame, Geometry},
};
use std::{cell::Cell, time::Duration};

// An application message makes iced rebuild every window. Keep the sampler's
// counters advancing even when there is no visible change to publish.
pub fn samples<T: Copy + PartialEq>(
    period: Duration,
    mut read: impl FnMut() -> T,
) -> impl Stream<Item = T> {
    stream::channel(1, async move |mut tx| {
        let mut interval = tokio::time::interval(period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last = None;
        loop {
            interval.tick().await;
            let value = read();
            if last.replace(value) != Some(value) && tx.send(value).await.is_err() {
                return;
            }
        }
    })
}

// Canvas state lives in the window's widget tree and survives unrelated app
// updates. iced checks dimensions itself, we track the other drawing inputs.
#[derive(Default)]
pub struct Layer<K> {
    key: Cell<Option<K>>,
    geometry: Cache,
}
impl<K: Copy + PartialEq> Layer<K> {
    pub fn draw(
        &self,
        key: K,
        renderer: &Renderer,
        bounds: Rectangle,
        paint: impl FnOnce(&mut Frame),
    ) -> Geometry {
        if self.key.replace(Some(key)) != Some(key) {
            self.geometry.clear();
        }
        self.geometry.draw_with_bounds(renderer, bounds, paint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::{Font, Pixels, Size, futures::StreamExt};

    #[test]
    fn geometry_reuses_only_matching_content_and_bounds() {
        let renderer = Renderer::new(Font::default(), Pixels(16.));
        let layer = Layer::default();
        let mut paints = 0;
        for (key, height) in [(1, 20.), (1, 20.), (2, 20.), (2, 30.), (2, 30.)] {
            let bounds = Rectangle::with_size(Size::new(100., height));
            layer.draw(key, &renderer, bounds, |_| paints += 1);
        }
        assert_eq!(paints, 3);
    }

    #[test]
    fn equal_samples_are_skipped_and_changes_are_published() {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                let mut readings = [1, 1, 2, 2, 1].into_iter();
                let stream = samples(Duration::from_millis(1), move || {
                    readings.next().unwrap_or(1)
                });
                let actual = tokio::time::timeout(
                    Duration::from_secs(2),
                    stream.take(3).collect::<Vec<_>>(),
                )
                .await
                .unwrap();
                assert_eq!(actual, [1, 2, 1]);
            });
    }
}
