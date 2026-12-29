// SPDX-License-Identifier: GPL-3.0-only
//! A release activates immediately. Only the lifetime of the passive overlay
//! depends on when iced actually draws the tiles.
use std::time::{Duration, Instant};

const MIN_VISIBLE: Duration = Duration::from_millis(210);
const PREVIEW_VISIBLE: Duration = Duration::from_millis(160);
const PREVIEW_LIMIT: Duration = Duration::from_millis(360);
const NO_FRAME_LIMIT: Duration = Duration::from_millis(900);

#[derive(Default)]
pub struct Feedback {
    first: Option<Instant>,
    content: Option<Instant>,
    pub released: Option<Instant>,
}

impl Feedback {
    pub fn needs_frame(&self, content_ready: bool) -> bool {
        self.first.is_none() || (self.content.is_none() && content_ready)
    }

    pub fn drawn(&mut self, now: Instant, content_ready: bool) {
        self.first.get_or_insert(now);
        if content_ready {
            self.content.get_or_insert(now);
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        let release = self.released?;
        let Some(first) = self.first else {
            // A removed or sleeping output may never deliver a redraw.
            return Some(release + NO_FRAME_LIMIT);
        };
        let limit = first + PREVIEW_LIMIT;
        Some(match self.content {
            Some(content) => (content + PREVIEW_VISIBLE)
                .max(first + MIN_VISIBLE)
                .min(limit),
            None => limit, // Capture denied or unavailable: still show titles and icons.
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_release_before_the_first_draw() {
        let start = Instant::now();
        let mut feedback = Feedback {
            released: Some(start),
            ..Default::default()
        };
        assert_eq!(feedback.deadline(), Some(start + NO_FRAME_LIMIT));
        let first = start + Duration::from_millis(260);
        feedback.drawn(first, true);
        feedback.drawn(first + Duration::from_millis(50), true);
        assert_eq!(feedback.deadline(), Some(first + MIN_VISIBLE));
        assert!(!feedback.needs_frame(true));
    }

    #[test]
    fn allow_time_for_a_late_preview_without_waiting_forever() {
        let first = Instant::now();
        let mut feedback = Feedback::default();
        feedback.drawn(first, false);
        assert!(!feedback.needs_frame(false));
        assert!(feedback.needs_frame(true));
        feedback.released = Some(first);
        assert_eq!(feedback.deadline(), Some(first + PREVIEW_LIMIT));
        let preview = first + Duration::from_millis(120);
        feedback.drawn(preview, true);
        assert_eq!(feedback.deadline(), Some(preview + PREVIEW_VISIBLE));
    }

    #[test]
    fn holding_does_not_time_out_and_long_holds_have_no_tail() {
        let first = Instant::now();
        let mut feedback = Feedback::default();
        feedback.drawn(first, true);
        assert_eq!(feedback.deadline(), None);
        let release = first + Duration::from_secs(2);
        feedback.released = Some(release);
        assert!(feedback.deadline().unwrap() < release);
    }
}
