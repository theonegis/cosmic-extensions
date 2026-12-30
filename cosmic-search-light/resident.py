"""A hidden, prebuilt overlay owned by one Gtk.Application per shortcut."""
import sys
from gi.repository import Gio, GLib, Gtk

from appearance import panel_opacity, theme


class Resident:
    def __init__(self, app, build):
        self.app = app
        self.build = build
        self.window = None
        self.dirty = True
        self.pending = 0
        self.monitor = Gio.AppInfoMonitor.get()
        self.monitor.connect('changed', self.invalidate)
        Gtk.IconTheme.get_default().connect('changed', self.invalidate)

    def invalidate(self, *_):
        # A desktop package update may write many entries in quick succession.
        self.dirty = True
        if not self.pending:
            self.pending = GLib.timeout_add(400, self.refresh)

    def refresh(self):
        self.pending = 0
        if self.dirty and (self.window is None or not self.window.get_visible()):
            self.prepare()
        return GLib.SOURCE_REMOVE

    def prepare(self, plain=False):
        settings = (theme(), panel_opacity(), plain)
        if self.window is not None and not self.dirty and settings == self.settings:
            return
        self.dirty = False
        previous = self.window
        window = Gtk.ApplicationWindow(application=self.app)
        try:
            ui = self.build(window, plain=plain)
            display = window.get_display()
            monitor = display.get_primary_monitor() or display.get_monitor(0)
            if monitor:
                rect = monitor.get_geometry()
                window.set_default_size(rect.width, rect.height)
                ui.prepare(rect, monitor.get_scale_factor())
        except Exception:
            window.destroy()
            self.dirty = True
            raise
        self.window, self.ui, self.settings = window, ui, settings
        if previous is not None:
            previous.destroy()
        window.connect('delete-event', lambda win, event: win.hide_on_delete())
        window.connect('hide', self.closed)

    def closed(self, window):
        if window == self.window:
            self.ui.reset()
            if self.dirty:
                self.invalidate()

    def close(self, *_):
        if self.window is not None:
            self.window.hide()

    def input(self, action, parameter):
        if self.window is None or not self.window.get_visible():
            self.toggle()
        entry = self.ui.entry
        entry.set_text(entry.get_text() + parameter.get_string())
        entry.set_position(-1)
        entry.grab_focus()

    def toggle(self, *_, plain=False):
        if self.window is not None and self.window.get_visible():
            if self.ui.can_toggle():
                self.window.hide()
            return
        self.prepare(plain)
        self.ui.before_show()
        self.window.show()
        self.ui.entry.grab_focus()


def run(name, app_id, build):
    GLib.set_prgname(name)
    app = Gtk.Application(application_id=app_id)
    def startup(app):
        app.hold()
        owner = Resident(app, build)
        app.connect('activate', owner.toggle)
        for key, arg, callback in [('input', GLib.VariantType.new('s'), owner.input),
                                   ('close', None, owner.close)]:
            action = Gio.SimpleAction.new(key, arg)
            action.connect('activate', callback)
            app.add_action(action)
        if name == 'cosmic-search-light':
            plain = Gio.SimpleAction.new('plain', None)
            plain.connect('activate', lambda *_: owner.toggle(plain=True))
            app.add_action(plain)
        owner.prepare()
    app.connect('startup', startup)
    return app.run(sys.argv)
