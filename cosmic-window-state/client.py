import sys
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib

first = sys.argv[1] == "1"
fixed = sys.argv[1] == "fixed"
app_id = {"fixed": "org.example.Fixed", "aux": "org.example.FilesDialog.Rename"}.get(sys.argv[1], "org.example.StateTest")
app = Gtk.Application(application_id=app_id)

def present(app):
    main = Gtk.ApplicationWindow(application=app, decorated=False)
    main.set_default_size(*((730, 460) if first else (400, 250)))
    if fixed:
        main.set_resizable(False)
    main.present()
    dialog = Gtk.Window(application=app, transient_for=main, modal=True, decorated=False)
    dialog.set_default_size(320, 200)
    def check():
        dialog.close()
        GLib.timeout_add(350, main.close)
    def show():
        dialog.present()
        GLib.timeout_add(450, check)
    GLib.timeout_add(700, show)

app.connect("activate", present)
app.run([])
