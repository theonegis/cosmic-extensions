// SPDX-License-Identifier: GPL-3.0-only
//! Sample only the greeter's wallpaper, never the desktop or the input field.
use crate::theme::Colors;
use cosmic::{
    Element, Renderer, Theme,
    iced::{
        Border, Color, Length, Rectangle, Shadow, Size, Vector,
        advanced::{
            Layout, Renderer as _, Widget, image as texture, layout, mouse, renderer, widget::Tree,
        },
    },
};
use image::DynamicImage;
use std::cell::{OnceCell, RefCell};

pub(crate) struct Frost {
    small: DynamicImage,
    blurred: OnceCell<DynamicImage>,
    tiles: RefCell<Vec<(Rectangle<u32>, texture::Handle)>>,
}

impl Frost {
    pub fn new(wallpaper: &DynamicImage) -> Self {
        Self {
            small: wallpaper.thumbnail(320, 320),
            blurred: OnceCell::new(),
            tiles: RefCell::default(),
        }
    }
    fn tile(&self, screen: Rectangle, panel: Rectangle) -> texture::Handle {
        let img = self.blurred.get_or_init(|| self.small.blur(3.5));
        // Match the centered ContentFit::Cover of the underlying image.
        let (w, h) = (img.width(), img.height());
        let scale = (screen.width / w as f32).max(screen.height / h as f32);
        let center = screen.center();
        let axis = |pos: f32, size: f32, origin: f32, limit: u32| {
            let start = (pos - origin) / scale + limit as f32 * 0.5;
            let offset = (start.floor() as u32).min(limit - 1);
            let end = ((start + size / scale).ceil() as u32).clamp(offset + 1, limit);
            (offset, end - offset)
        };
        let (x, width) = axis(panel.x, panel.width, center.x, w);
        let (y, height) = axis(panel.y, panel.height, center.y, h);
        let region = Rectangle {
            x,
            y,
            width,
            height,
        };
        let mut tiles = self.tiles.borrow_mut();
        if let Some((_, handle)) = tiles.iter().find(|(prev, _)| *prev == region) {
            return handle.clone();
        }
        let tile = img.crop_imm(x, y, width, height);
        let mut pixels = tile
            .resize(256, 256, image::imageops::FilterType::Triangle)
            .into_rgba8();
        // The source sits below the screen shade. Keep the grain fixed between redraws.
        let mut seed = 1u32;
        for pixel in pixels.pixels_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let grain = (seed >> 29) as i16 - 3;
            for channel in &mut pixel.0[..3] {
                *channel = (i16::from(*channel) * 3 / 4 + grain).max(0) as u8;
            }
        }
        let handle = texture::Handle::from_rgba(pixels.width(), pixels.height(), pixels.into_raw());
        // Keep the status strip and its menu cached together, even on two outputs.
        if tiles.len() >= 4 {
            tiles.remove(0);
        }
        tiles.push((region, handle.clone()));
        handle
    }
}

pub(crate) struct Panel<'a>(pub Option<&'a Frost>, pub Colors);

impl<'a> Panel<'a> {
    pub fn behind<M: 'a>(self, content: Element<'a, M>) -> Element<'a, M> {
        cosmic::iced::widget::stack![content]
            .push_under(Element::new(self))
            .into()
    }
}

impl<M> Widget<M, Theme, Renderer> for Panel<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn draw(
        &self,
        _: &Tree,
        r: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        screen: &Rectangle,
    ) {
        use texture::Renderer as _;
        let bounds = layout.bounds();
        let c = self.1;
        let radius = 20.into();
        let mut base = c.panel_tint();
        base.a = 1.;
        r.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    radius,
                    width: 1.,
                    color: Color::WHITE.scale_alpha(if c.ink == Color::BLACK {
                        0.56
                    } else {
                        0.22
                    }),
                },
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.25),
                    offset: Vector::new(0., 5.),
                    blur_radius: 18.,
                },
                ..Default::default()
            },
            base,
        );
        if let Some(frost) = self.0 {
            // Quad and image batches can draw in different orders by backend.
            // Blend the wallpaper over the opaque tint, never a later quad over it.
            let mut image =
                texture::Image::new(frost.tile(*screen, bounds)).opacity(1. - c.panel_tint().a);
            image.border_radius = radius;
            r.draw_image(image, bounds, bounds);
        }
    }
}
