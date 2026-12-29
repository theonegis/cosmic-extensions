"""A synthetic frameless Wayland surface with a transparent margin on the picker. No chat data."""
import sys
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, GLib, Gtk

kind = sys.argv[1]
shadow = kind in ("picker", "main-shadow", "control-shadow")
GLib.set_prgname("other" if kind.startswith("control") else "wechat")
Gtk.init()
css = Gtk.CssProvider()
bg = b"transparent" if shadow or kind == "main-alpha" else b"white"
css.load_from_data(b"window { background-color: " + bg + b"; box-shadow:none; }")
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, 800)
window = Gtk.Window(title="微信" if kind.startswith("main") else "Test", decorated=False)
window.set_default_size(770, 610)
area = Gtk.DrawingArea()
area.set_size_request(220, 120)
def draw(_, cr, w, h):
    cr.set_source_rgb(1, 1, 1)
    margin = 24 if shadow else 0
    cr.rectangle(margin, margin, w-2*margin, h-2*margin)
    cr.fill()
area.set_draw_func(draw)
window.set_child(area)
window.present()
GLib.MainLoop().run()
