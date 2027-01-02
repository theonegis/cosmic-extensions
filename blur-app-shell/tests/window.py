"""Opaque Wayland clients for the nested compositor test."""
import signal
import sys

import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, GLibUnix, Gtk

backdrop = sys.argv[1] == "Backdrop"
blue = False


def draw(_, cr, width, height):
    cr.set_source_rgb(int(not blue), int(not blue), 1)
    cr.paint()
    if "--buttons" in sys.argv:
        cr.set_source_rgb(.1,.1,.1)
        cr.set_line_width(1.5)
        step=44 if "--wide" in sys.argv else 32
        cr.move_to(width-2.5*step-5,21)
        cr.line_to(width-2.5*step+5,21)
        cr.rectangle(width-1.5*step-4,14,8,8)
        cr.move_to(width-step/2-4,14)
        cr.line_to(width-step/2+4,22)
        cr.move_to(width-step/2+4,14)
        cr.line_to(width-step/2-4,22)
        cr.stroke()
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
    if backdrop:
        def toggle():
            global blue
            blue = not blue
            drawing.queue_draw()
            return GLib.SOURCE_CONTINUE

        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, toggle)
    elif sys.argv[1] == "Foreground":
        if "--buttons" in sys.argv:
            model = Gio.Menu()
            model.append("Test context action", "win.test")
            window.add_action(Gio.SimpleAction.new("test", None))
            menu = Gtk.PopoverMenu.new_from_model(model)
            menu.set_parent(drawing)
            menu.set_has_arrow(False)
            click = Gtk.GestureClick(button=3)

            def show_menu(_, count, x, y):
                point = Gdk.Rectangle()
                point.x, point.y, point.width, point.height = int(x), int(y), 1, 1
                menu.set_pointing_to(point)
                menu.popup()

            click.connect("pressed", show_menu)
            drawing.add_controller(click)
        if "--splash" in sys.argv:
            window.set_title("正在启动…")

            def change_role():
                if window.get_title() == "正在启动…":
                    window.set_title("Sign in")
                elif window.get_title() != "Foreground":
                    window.set_title("Foreground")
                else:
                    window.set_modal(not window.get_modal())
                drawing.queue_draw()
                return GLib.SOURCE_CONTINUE

            GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR2, change_role)

        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1,
                            lambda: drawing.queue_draw() or GLib.SOURCE_CONTINUE)
    window.set_child(drawing)
    window.present()


app = Gtk.Application(application_id="org.example." + sys.argv[1])
app.connect("activate", run)
app.run([])
