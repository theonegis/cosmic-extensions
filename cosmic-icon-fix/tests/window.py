"""A blank test window with a known Wayland app_id; never opens the real app."""
import sys
import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib

GLib.set_prgname(sys.argv[1])
Gtk.init()
window = Gtk.Window(title=sys.argv[2], decorated=False)
window.set_default_size(540, 410)
window.set_child(Gtk.Label(label=sys.argv[2]))
window.present()
GLib.MainLoop().run()
