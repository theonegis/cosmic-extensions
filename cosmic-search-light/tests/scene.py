"""Pattern and panel for the isolated nested compositor test."""
import sys
from pathlib import Path
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import GLib, Gtk

home = Path.home()
phase = home / 'phase'


def backdrop():
    win = Gtk.Window(decorated=False)
    win.fullscreen()
    area = Gtk.DrawingArea()
    win.add(area)

    def draw(_, cr):
        blue = phase.read_text().strip() == 'blue'
        cr.set_source_rgb(int(not blue), int(not blue), 1)
        cr.paint()
        cr.set_source_rgb(0, 0, 0)
        for x in range(0, area.get_allocated_width(), 24):
            cr.rectangle(x, 0, 12, area.get_allocated_height())
        cr.fill()

    area.connect('draw', draw)
    win.show_all()
    def redraw():
        area.queue_draw()
        return True

    GLib.timeout_add(150, redraw)
    Gtk.main()


def foreground():
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    from light import Light, style
    frost = style(False)
    win = Gtk.ApplicationWindow()
    ui = Light(win, frost=frost)
    win.connect('destroy', Gtk.main_quit)
    win.show()
    last = None

    def update():
        nonlocal last
        mode = phase.read_text().strip()
        if mode != last:
            if mode == 'open':
                ui.toggle_modes()
            elif mode == 'small':
                ui.changed()
            elif mode == 'suggestions':
                ui.frequent.history = home / 'test-searches.json'
                for app_id in list(ui.catalog.applications)[:8]:
                    ui.frequent.record(app_id)
                ui.changed()
                assert len(ui.items) == 7
            elif mode == 'stop':
                win.destroy()
                return False
            last = mode
        rect = ui.panel.get_allocation()
        active = ui.panel.get_style_context().has_class('frosted')
        (home / 'geometry').write_text(f'{rect.x} {rect.y} {rect.width} {rect.height} {int(active)}')
        return True

    GLib.timeout_add(80, update)
    Gtk.main()


if sys.argv[1] == 'backdrop':
    backdrop()
else:
    foreground()
