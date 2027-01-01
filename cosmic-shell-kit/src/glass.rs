// SPDX-License-Identifier: GPL-3.0-only
//! One translucent surface per popup, desktop card or notification. Text and
//! controls remain opaque. The compositor supplies the actual backdrop blur.
use cosmic::{
    Theme,
    iced::{Border, Color, gradient::Linear, widget::container::Style},
};

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

fn luminance(c: Color) -> f32 {
    let [r, g, b, _] = c.into_linear();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

// Model a black backdrop under light glass, white under dark glass.
pub fn contrast(c: Color, base: Color, dark: bool) -> f32 {
    let behind = if dark { Color::WHITE } else { Color::BLACK };
    let a = luminance(c);
    let b = luminance(mix(behind, base, base.a));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn colors(theme: &Theme, blur: bool) -> (Color, Color) {
    let t = theme.cosmic();
    let bg = t.bg_color().into();
    let ink = t.on_bg_color().into();
    if !blur || t.is_high_contrast {
        return (Color { a: 1., ..bg }, t.bg_divider().into());
    }
    let accent = t.accent_color().into();
    let mut base = mix(bg, accent, 0.035);
    let floor = if t.is_dark { 0.70 } else { 0.56 };
    base.a = (t.alpha_map.blurred_alpha(t.frosted) - 0.04).clamp(floor, 0.80);
    // Custom palettes may have less contrast than the default themes.
    while base.a < 1. && contrast(ink, base, t.is_dark) < 4.5 {
        base.a = (base.a + 0.04).min(1.);
    }
    let mut rim = mix(ink, accent, 0.25);
    rim.a = if t.is_dark { 0.27 } else { 0.18 };
    (base, rim)
}

pub fn style(theme: &Theme, radius: [f32; 4], (base, rim): (Color, Color)) -> Style {
    let ink = theme.cosmic().on_bg_color().into();
    // A subtle change in density along the surface avoids a flat acrylic tint.
    let background = if base.a < 1. {
        let edge = Color {
            a: (base.a + 0.04).min(1.),
            ..base
        };
        Linear::new(0.).add_stop(0., edge).add_stop(1., base).into()
    } else {
        base.into()
    };
    Style {
        background: Some(background),
        text_color: Some(ink),
        icon_color: Some(ink),
        border: Border {
            color: rim,
            width: 1.,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_protects_text_and_respects_high_contrast_and_disabled_blur() {
        for theme in [
            Theme::light(),
            Theme::dark(),
            Theme::light_hc(),
            Theme::dark_hc(),
        ] {
            let t = theme.cosmic();
            assert_eq!(colors(&theme, false).0.a, 1.);
            let base = colors(&theme, true).0;
            assert_eq!(base.a == 1., t.is_high_contrast);
            assert!(contrast(t.on_bg_color().into(), base, t.is_dark) >= 4.5);
        }
    }
}
