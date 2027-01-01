"""Drive only the isolated Xvfb seat created by nested.sh."""
from ctypes import CDLL, c_void_p
from pathlib import Path
import subprocess
import sys

assert Path.home().parent == Path('/tmp') and Path.home().name.startswith('dam-shell-test-')
if sys.argv[1] == 'wallpaper':
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk
    import cairo

    win = Gtk.Window()
    surface = c_void_p(hash(win))
    layer = CDLL("libgtk-layer-shell.so.0")
    layer.gtk_layer_init_for_window(surface)
    layer.gtk_layer_set_layer(surface, 0)  # background, visible under Overview
    for edge in range(4):
        layer.gtk_layer_set_anchor(surface, edge, 1)

    def paint(area, cr):
        gradient = cairo.LinearGradient(0, 0, 1280, 800)
        gradient.add_color_stop_rgb(0, 0.12, 0.74, 0.98)
        gradient.add_color_stop_rgb(0.53, 0.34, 0.16, 0.74)
        gradient.add_color_stop_rgb(1, 1, 0.38, 0.18)
        cr.set_source(gradient)
        cr.paint()
        cr.set_source_rgba(1, 1, 1, 0.65)
        for x in range(0, area.get_allocated_width(), 12):
            cr.rectangle(x, 0, 6, area.get_allocated_height())
        cr.fill()

    drawing = Gtk.DrawingArea()
    drawing.connect('draw', paint)
    win.add(drawing)
    win.show_all()
    Gtk.main()
    sys.exit()
x = CDLL('libX11.so.6')
x.XOpenDisplay.restype = c_void_p
t = CDLL('libXtst.so.6')
d = c_void_p(x.XOpenDisplay(None))
win = int(subprocess.check_output(["xwininfo", "-name", "Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
if sys.argv[1] == 'hover':
    px, py = map(int, sys.argv[2:])
    t.XTestFakeMotionEvent(d,0,px-10,py,50)
    t.XTestFakeMotionEvent(d,0,px,py,60)
elif sys.argv[1]=='key':
    for value in (1,0):
        t.XTestFakeKeyEvent(d,int(sys.argv[2]),value,75)
else:
    quick = sys.argv[1] == 'grab'
    start, sy, end, ey = map(int,sys.argv[2:] if quick else sys.argv[1:])
    # The first absolute move from the desktop edge only enters the layer.
    t.XTestFakeMotionEvent(d,0,start-10,sy,80)
    t.XTestFakeMotionEvent(d,0,start,sy,20 if quick else 100)
    t.XTestFakeButtonEvent(d,1,1,20 if quick else 100)
    for i in range(1,6):
        t.XTestFakeMotionEvent(d,0,start+(end-start)*i//5,sy+(ey-sy)*i//5,60)
    t.XTestFakeButtonEvent(d,1,0,140)
x.XSync(d,0)
