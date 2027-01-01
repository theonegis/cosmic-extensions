"""An isolated native Wayland text field, with independently movable focus."""
import signal
import sys
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, GLib, GLibUnix, Gio


def activate(app):
    win = Gtk.ApplicationWindow(application=app)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    entry, button = Gtk.Entry(), Gtk.Button(label="No input")
    box.append(button)
    box.append(entry)
    win.set_child(box)
    win.set_default_size(420, 280)
    if "--fullscreen" in sys.argv: win.fullscreen()
    win.present()
    button.grab_focus()
    for sig, widget in [(signal.SIGUSR1,entry), (signal.SIGUSR2,button)]:
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, sig, lambda w=widget: (w.grab_focus(),True)[1])


app = Gtk.Application(application_id='org.example.'+sys.argv[1],flags=Gio.ApplicationFlags.NON_UNIQUE)
app.connect("activate",activate)
app.run([])
