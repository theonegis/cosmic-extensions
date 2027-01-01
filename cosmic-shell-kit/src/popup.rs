// SPDX-License-Identifier: GPL-3.0-only
//! Shared by the independent libcosmic applets. Never poll an idle popup.
#[path = "glass.rs"]
pub mod glass;

use super::Msg;
use cosmic::{Element, app::Task, iced::Length, widget};
use std::time::{Duration, Instant};

// Use one background, retaining the applet's anchor and autosizing protocol.
pub fn container<'a>(
    applet: &cosmic::applet::Context,
    content: Element<'a, Msg>,
) -> widget::autosize::Autosize<'a, Msg, cosmic::Theme, cosmic::Renderer> {
    use cosmic::{
        applet::cosmic_panel_config::PanelAnchor,
        iced::{
            Limits,
            alignment::{Horizontal, Vertical},
        },
    };
    let (x, y) = match applet.anchor {
        PanelAnchor::Top => (Horizontal::Center, Vertical::Top),
        PanelAnchor::Bottom => (Horizontal::Center, Vertical::Bottom),
        PanelAnchor::Left => (Horizontal::Left, Vertical::Center),
        PanelAnchor::Right => (Horizontal::Right, Vertical::Center),
    };
    let surface = widget::container(content).class(cosmic::theme::Container::custom(|theme| {
        let t = theme.cosmic();
        glass::style(
            theme,
            t.corner_radii.radius_m,
            glass::colors(theme, t.frosted_applets),
        )
    }));
    widget::autosize::autosize(
        widget::container(surface).align_x(x).align_y(y),
        cosmic::iced::id::Id::new("cosmic-applet-autosize"),
    )
    .limits(Limits::NONE.width(360.).min_height(1.).max_height(1000.))
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    Moved(usize, f32),
    Timeout(Instant),
}

#[derive(Default)]
pub struct Scroll {
    // Weather can show a window, search results and saved cities at once.
    offsets: [f32; 3],
    active: Option<usize>,
    deadline: Option<Instant>,
    timer: Option<Instant>,
}

impl Scroll {
    pub fn list<'a>(
        &self,
        index: usize,
        content: impl Into<Element<'a, Msg>>,
        height: impl Into<Length>,
    ) -> Element<'a, Msg> {
        let width = if self.active == Some(index) { 4. } else { 0. };
        widget::scrollable(content)
            .width(Length::Fill)
            .height(height)
            .scrollbar_width(width)
            .scroller_width(width)
            .on_scroll(move |v| Msg::Scroll(Event::Moved(index, v.absolute_offset().y)))
            .into()
    }

    pub fn update(&mut self, event: Event) -> Task<Msg> {
        let now = Instant::now();
        match event {
            Event::Moved(i, y) => {
                // The first layout and content refreshes also report a viewport.
                if self.offsets[i] == y {
                    return Task::none();
                }
                self.offsets[i] = y;
                self.active = Some(i);
                self.deadline = Some(now + Duration::from_millis(800));
            }
            Event::Timeout(at) if self.timer == Some(at) => {
                self.timer = None;
                if self.deadline.is_some_and(|end| end <= now) {
                    self.active = None;
                    self.deadline = None;
                }
            }
            _ => return Task::none(),
        }
        if let Some(at) = self.deadline
            && self.timer.is_none()
        {
            self.timer = Some(at);
            return Task::perform(
                async move { tokio::time::sleep_until(at.into()).await },
                move |_| cosmic::Action::App(Msg::Scroll(Event::Timeout(at))),
            );
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_movement_reveals_the_current_list_and_extends_one_timer() {
        let mut scroll = Scroll::default();
        let _ = scroll.update(Event::Moved(0, 0.));
        assert!(scroll.timer.is_none());
        let _ = scroll.update(Event::Moved(1, 20.));
        let first = scroll.timer.unwrap();
        let _ = scroll.update(Event::Moved(1, 20.));
        assert_eq!(scroll.deadline, Some(first));
        let _ = scroll.update(Event::Moved(2, 5.));
        assert_eq!(scroll.timer, Some(first));
        assert_eq!(scroll.active, Some(2));
        let _ = scroll.update(Event::Timeout(first - Duration::from_secs(1)));
        assert_eq!(scroll.active, Some(2));
        scroll.deadline = Some(Instant::now());
        let _ = scroll.update(Event::Timeout(first));
        assert!(scroll.active.is_none() && scroll.timer.is_none());
    }
}
