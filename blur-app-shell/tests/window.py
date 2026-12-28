"""Opaque Wayland clients for the nested compositor test."""
import sys

import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

backdrop = sys.argv[1] == "Backdrop"


def draw(_, cr, width, height):
    cr.set_source_rgb(1, 1, 1)
    cr.paint()
    if backdrop:
        cr.set_source_rgb(0, 0, 0)
        for x in range(0, width, 40):
            cr.rectangle(x, 0, 20, height)
        cr.fill()


def run(app):
    window = Gtk.ApplicationWindow(application=app, title=sys.argv[1], decorated=False)
    window.set_default_size(*((1180, 720) if backdrop else (540, 420)))
    drawing = Gtk.DrawingArea()
    drawing.set_draw_func(draw)
    window.set_child(drawing)
    window.present()


app = Gtk.Application(application_id="org.example." + sys.argv[1])
app.connect("activate", run)
app.run([])
