"""Place a system wallpaper behind the virtual desktop's test grid."""
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, GdkPixbuf

window = Gtk.Window(decorated=False)
window.fullscreen()
wallpaper = GdkPixbuf.Pixbuf.new_from_file_at_scale(
    '/usr/share/backgrounds/cosmic/system76-cosmic-dark.png', 1280, 800, False)
window.add(Gtk.Image.new_from_pixbuf(wallpaper))
window.show_all()
Gtk.main()
