"""A synthetic frameless Wayland surface with a transparent margin. No chat data."""
import sys
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, GLib, Gtk

kind = sys.argv[1]
GLib.set_prgname("other" if kind == "control" else "wechat")
Gtk.init()
css = Gtk.CssProvider()
css.load_from_data(b"window { background-color: transparent; box-shadow:none; }")
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, 800)
window = Gtk.Window(title="微信" if kind == "main" else "Test", decorated=False)
window.set_default_size(770, 610)
area = Gtk.DrawingArea()
def draw(_, cr, w, h):
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(24, 24, w-48, h-48)
    cr.fill()
area.set_draw_func(draw)
window.set_child(area)
window.present()
GLib.MainLoop().run()
