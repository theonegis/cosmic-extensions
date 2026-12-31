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
if "--large" in sys.argv:
    from pathlib import Path
    change = Path.home() / "change-color"
    window.set_default_size(2240, 1360)
    window.set_resizable(False)
    box = Gtk.Box(homogeneous=True)
    css = Gtk.CssProvider()
    css.load_from_data(b"#red {background: #ea2046;} #blue {background: #1064d5;} #green {background: #10d580;}")
    Gtk.StyleContext.add_provider_for_display(window.get_display(), css, 800)
    for color in ["red", "green"]:
        label = Gtk.Label(label=color, hexpand=True)
        label.set_name(color)
        box.append(label)
    window.set_child(box)

    def animate(widget, tick):
        if change.exists():
            box.get_first_child().set_name("blue")
            return False
        box.get_first_child().set_label(str(tick.get_frame_counter()))
        return True
    window.add_tick_callback(animate)
window.present()
GLib.MainLoop().run()
