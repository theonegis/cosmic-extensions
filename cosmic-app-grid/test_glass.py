"""Measure GTK's composited colors against the hardest neutral backgrounds."""
import unittest
from unittest.mock import patch

import cairo
from grid import Gdk, Gtk, style
import appearance


def luminance(rgb):
    def linear(c):
        return c / 12.92 if c <= .04045 else ((c + .055) / 1.055)**2.4
    return sum(weight * linear(c) for weight, c in zip((.2126, .7152, .0722), rgb))


def contrast(text, background):
    fg = [v * text.alpha + b * (1 - text.alpha)
          for v, b in zip((text.red, text.green, text.blue), background)]
    a, b = sorted((luminance(fg), luminance(background)))
    return (b + .05) / (a + .05)


@unittest.skipUnless(Gdk.Display.get_default(), 'requires GTK display')
class GlassTest(unittest.TestCase):
    def test_readability(self):
        for dark in (True, False):
            with patch.object(appearance, 'panel_opacity', return_value=appearance.FROST_OPACITY):
                style(dark)
                appearance.style(dark)
            for name, labels in [('grid-panel', ('app',)), ('panel', ('name', 'source', 'detail'))]:
                window = Gtk.OffscreenWindow()
                self.addCleanup(window.destroy)
                window.set_name('app-grid' if name == 'grid-panel' else 'search-light')
                panel = Gtk.Box(name=name)
                panel.get_style_context().add_class('frosted')
                window.add(panel)
                row = Gtk.Button() if name == 'grid-panel' else Gtk.ListBoxRow()
                panel.add(row)
                children = Gtk.Box()
                row.add(children)
                for label in labels:
                    children.add(Gtk.Label(name=label, label='测试'))
                window.show_all()
                for chosen in (False, True):
                    if chosen:
                        row.get_style_context().add_class('chosen')
                    # Flatten onto white in dark mode and black in light mode.
                    swatch = cairo.ImageSurface(cairo.FORMAT_ARGB32, 300, 160)
                    cr = cairo.Context(swatch)
                    cr.set_source_rgb(*([int(dark)] * 3))
                    cr.paint()
                    for part in (window, panel, row):
                        Gtk.render_background(part.get_style_context(), cr, 0, 0, 300, 160)
                    samples = []
                    for x, y in ((24, 24), (150, 80), (276, 136)):
                        i = swatch.get_stride() * y + 4*x
                        bg = [c / 255 for c in reversed(swatch.get_data()[i:i+3])]
                        for child in children.get_children():
                            color = child.get_style_context().get_color(Gtk.StateFlags.NORMAL)
                            samples.append(contrast(color, bg))
                    with self.subTest(dark=dark, name=name, chosen=chosen):
                        print(name, "dark" if dark else "light", "chosen" if chosen else "base", round(min(samples),2))
                        self.assertGreaterEqual(min(samples), 4.5, samples)
