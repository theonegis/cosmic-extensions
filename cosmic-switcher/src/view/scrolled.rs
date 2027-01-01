// SPDX-License-Identifier: GPL-3.0-only
//! Wayland child surfaces bypass iced's scroll translation and clipping.
use super::*;
use cosmic::iced::core::{Layout, Widget, layout, mouse, renderer, widget::Tree};
use cosmic::{Renderer, Theme};

pub(super) struct Scrolled(pub Subsurface);
type Child = dyn Widget<Msg, Theme, Renderer>;

fn position(layout: Layout<'_>, viewport: &Rectangle) -> Option<layout::Node> {
    let bounds = layout.bounds();
    // Subsurface exposes only a destination size. Cropping by changing that
    // size would squash the entire image, so draw only complete thumbnails.
    bounds.is_within(viewport).then(|| {
        layout::Node::new(bounds.size()).move_to(bounds.position() - layout.virtual_offset())
    })
}

impl Widget<Msg, Theme, Renderer> for Scrolled {
    fn size(&self) -> Size<Length> {
        (&self.0 as &Child).size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        (&mut self.0 as &mut Child).layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(node) = position(layout, viewport) {
            (&self.0 as &Child).draw(
                tree,
                renderer,
                theme,
                style,
                Layout::new(&node),
                cursor,
                viewport,
            );
        }
    }
}

#[test]
fn scroll_moves_previews_with_cards_and_hides_partial_surfaces() {
    use iced::{Point, Vector};
    let viewport = Rectangle::new(Point::new(0., 375.), Size::new(640., 300.));
    let node = layout::Node::new(Size::new(120., 80.)).move_to(Point::new(20., 400.));
    let layout = Layout::new(&node).with_virtual_offset(Vector::new(0., 150.));
    let moved = position(layout, &viewport).unwrap().bounds();
    assert_eq!(moved.position(), Point::new(20., 250.));
    assert_eq!(moved.size(), node.bounds().size());
    let cut_top = Rectangle {
        y: 410.,
        ..viewport
    };
    let cut_bottom = Rectangle {
        height: 100.,
        ..viewport
    };
    assert!(position(layout, &cut_top).is_none());
    assert!(position(layout, &cut_bottom).is_none());
}
