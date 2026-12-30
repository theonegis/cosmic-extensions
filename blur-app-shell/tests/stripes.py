"""Stripe pattern for the isolated nested compositor test."""
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk


def backdrop():
    win = Gtk.Window(decorated=False)
    win.fullscreen()
    area = Gtk.DrawingArea()
    win.add(area)

    def draw(_, cr):
        cr.set_source_rgb(1, 1, 1)
        cr.paint()
        cr.set_source_rgb(0, 0, 0)
        for x in range(0, area.get_allocated_width(), 24):
            cr.rectangle(x, 0, 12, area.get_allocated_height())
        cr.fill()

    area.connect('draw', draw)
    win.show_all()
    Gtk.main()


backdrop()
