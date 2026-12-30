#!/usr/bin/python3
"""A single-instance, resident COSMIC application grid."""
import ctypes as C
from functools import lru_cache
from pathlib import Path
import sys

import gi
gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
from gi.repository import Gdk, Gio, GLib, Gtk, Pango

ROOT = Path(__file__).resolve().parent
SHARED = ROOT.parent / 'cosmic-search-light'
if not (ROOT / 'search.py').exists():
    sys.path.insert(1, str(SHARED))
from search import Catalog
from appearance import apply_css, glass_css, theme
from resident import run

COLUMNS = 10
TILE_WIDTH = 120
RADIUS = 22
INSET = 18
HEADER = 60
APP_ID = 'io.github.theonegis.CosmicAppGrid'


def geometry(width, height, count):
    """Logical pixels. Fit whole rows so the last visible label is readable."""
    cell = min(TILE_WIDTH, (width - 2 * INSET - 32) // COLUMNS)
    panel_width = COLUMNS * cell + 2 * INSET
    available = int(height * .8)
    trim = 2 * INSET + HEADER
    icon = max(16, min(64, round(cell * .55), cell - 14))
    preferred = icon + 68
    rows = max(1, (count + COLUMNS - 1) // COLUMNS)
    room = max(1, available - trim)
    capacity = max(1, round(room / preferred))
    if room // capacity < icon + 56:
        capacity = max(1, capacity - 1)
    row = min(preferred + 8, room // capacity)
    icon = min(icon, max(16, row - 56))
    return panel_width, min(available, trim + min(rows, capacity) * row), row, icon


def style(dark=None):
    dark, font, palette = theme(dark)
    css = palette + glass_css('#grid-panel', dark) + f"""
    window#app-grid {{ background: rgba(0,0,0,.12); }}
    #grid-panel {{
        background: alpha(@surface,.985); border: 1px solid alpha(@ink,.14);
        border-radius: {RADIUS}px; padding: {INSET-1}px;
        box-shadow: 0 12px 36px rgba(0,0,0,.19), 0 2px 8px rgba(0,0,0,.09);
    }}
    #grid-panel * {{
        font-family: "{font}", Sans; color: @ink; font-size: 14px;
        text-shadow: none; -gtk-icon-shadow: none;
    }}
    #grid-panel viewport, #grid-panel scrolledwindow, #grid-panel undershoot,
    #grid-panel button {{
        background: transparent; border: 0; padding: 0; margin: 0;
        box-shadow: none; outline: none; min-width: 0; min-height: 0;
    }}
    #grid-panel button {{ border-radius: 14px; transition: background-color 90ms; }}
    #grid-panel button label {{ font-weight: 500; }}
    #grid-panel button:hover {{ background-color: alpha(@surface,.38);
        box-shadow: inset 0 0 0 1px alpha(@ink,.10); }}
    #grid-panel button.chosen {{ background-color: alpha(mix(@surface, @accent, .20), .58);
        box-shadow: inset 0 0 0 2px alpha(@accent,.65); }}
    #grid-panel button:active {{ background-color: alpha(mix(@surface, @accent, .27), .74); }}
    #grid-panel entry {{ background: alpha(@surface,.55); border: 1px solid alpha(@accent,.52);
        border-radius: 12px; padding: 0 12px; margin: 4px 0 14px; min-height: 40px; font-size: 16px;
        caret-color: @detail_accent; box-shadow: inset 0 1px rgba(255,255,255,.18); }}
    #grid-panel #hint, #grid-panel entry image {{ color: @muted; font-size: 15px; }}
    #grid-panel entry selection {{ background-color: alpha(@accent,.25); }}
    #grid-panel scrollbar {{ background: transparent; border: none; }}
    #grid-panel scrollbar slider {{ background: alpha(@ink,.28); min-width: 5px; }}
    """
    apply_css(css, 850)


def native(widget):
    pointer = C.pythonapi.PyCapsule_GetPointer
    pointer.argtypes = [C.py_object, C.c_char_p]
    pointer.restype = C.c_void_p
    return C.c_void_p(pointer(widget.__gpointer__, None))


def overlay(window, panel):
    layer = C.CDLL('libgtk-layer-shell.so.0')
    if not layer.gtk_layer_is_supported():
        raise RuntimeError('需要支持 layer-shell 的 Wayland 会话')
    window.set_visual(window.get_screen().get_rgba_visual())
    win = native(window)
    layer.gtk_layer_init_for_window(win)
    layer.gtk_layer_set_namespace(win, b'cosmic-app-grid')
    layer.gtk_layer_set_layer(win, 3)
    layer.gtk_layer_set_keyboard_mode(win, 1)
    layer.gtk_layer_set_exclusive_zone(win, -1)
    for edge in range(4):
        layer.gtk_layer_set_anchor(win, edge, 1)
    path = ROOT / 'frost.so'
    try:
        bridge = C.CDLL(str(path if path.exists() else SHARED / 'build/frost.so'))
        bridge.frost_attach.argtypes = [C.c_void_p, C.c_int]
        bridge.frost_attach.restype = None
        bridge.frost_attach(native(panel), RADIUS)
        return bridge
    except (OSError, AttributeError):
        return None


@lru_cache(maxsize=128)
def load_icon(icon, size, scale):
    theme = Gtk.IconTheme.get_default()
    info = theme.lookup_by_gicon_for_scale(icon, size, scale, Gtk.IconLookupFlags.FORCE_SIZE)
    if info and not info.is_symbolic():
        try:
            return Gdk.cairo_surface_create_from_pixbuf(info.load_icon(), scale, None)
        except GLib.Error:
            pass
    return None


def icon_for(item, size, scale):
    theme = Gtk.IconTheme.get_default()
    icon = item.icon
    if isinstance(icon, str):
        icon = Gio.ThemedIcon.new(icon)
    if not theme.lookup_by_gicon(icon, size, Gtk.IconLookupFlags.FORCE_SIZE):
        ident = item.value.get_id().removesuffix('.desktop')
        names = [ident, ident.lower(), ident.rsplit('.', 1)[-1].lower()]
        if isinstance(icon, Gio.ThemedIcon):
            names += [Path(n).stem for n in icon.get_names()]
        icon = Gio.ThemedIcon.new_from_names(names + ['application-x-executable'])
    surface = load_icon(icon, size, scale)
    if surface is not None:
        return Gtk.Image.new_from_surface(surface)
    picture = Gtk.Image.new_from_gicon(icon, Gtk.IconSize.DIALOG)
    picture.set_pixel_size(size)
    return picture


class AppName(Gtk.Label):
    """Reserve the same space below every icon, even when a name wraps."""
    def __init__(self, button, title):
        super().__init__(label=title, ellipsize=Pango.EllipsizeMode.END,
                         max_width_chars=1, margin_start=8, margin_end=8,
                         vexpand=True, yalign=0)
        self.set_single_line_mode(True)
        self.set_lines(1)
        self.expanded = False
        button.connect('state-flags-changed', self.hover)

    def hover(self, button, previous):
        active = bool(button.get_state_flags() & Gtk.StateFlags.PRELIGHT)
        if active != self.expanded:
            self.expanded = active
            self.queue_draw()

    def do_draw(self, cr):
        if not self.expanded or not self.get_layout().is_ellipsized():
            return Gtk.Label.do_draw(self, cr)
        # Keep GTK's single-line size request. Only paint the wrapped layout
        # in the reserved caption area, without moving the other rows.
        layout = self.create_pango_layout(self.get_text())
        w, h = self.get_allocated_width(), self.get_allocated_height()
        layout.set_width(w * Pango.SCALE)
        layout.set_wrap(Pango.WrapMode.WORD_CHAR)
        layout.set_alignment(Pango.Alignment.CENTER)
        width, height = layout.get_pixel_size()
        scale = min(1, w / max(width, 1), h / max(height, 1))
        cr.save()
        cr.translate(w * (1 - scale) / 2, 0)
        cr.scale(scale, scale)
        Gtk.render_layout(self.get_style_context(), cr, 0, 0, layout)
        cr.restore()
        return True


class Grid:
    def __init__(self, window, catalog=None, preview=False):
        self.win = window
        self.catalog = catalog or Catalog()
        self.apps = sorted(self.catalog.applications.values(),
                           key=lambda app: (GLib.utf8_collate_key(app.title.casefold(), -1), app.value.get_id()))
        self.items = self.apps
        self.buttons = []
        self.index = -1
        self.viewport = None
        self.scale = window.get_scale_factor()
        self.pending = 0
        self.first_frame = None
        self.composing = False
        window.set_name('app-grid')
        window.set_title('应用程序')
        window.set_decorated(False)
        self.panel = Gtk.Box(name='grid-panel', orientation=Gtk.Orientation.VERTICAL,
                             halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        backdrop = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        backdrop.pack_start(self.panel, True, True, 0)
        window.add(backdrop)
        if not preview:
            self.bridge = overlay(window, self.panel)
        self.panel.set_opacity(0)
        self.panel.connect_after('draw', self.drawn)
        header = Gtk.Overlay(halign=Gtk.Align.CENTER)
        self.entry = Gtk.SearchEntry(width_chars=1)
        self.entry.get_accessible().set_name('搜索应用程序')
        header.add(self.entry)
        # GtkEntry normally hides its placeholder on focus. This field is
        # focused from the first frame, including while an IME is composing.
        self.hint = Gtk.Label(name='hint', label='搜索应用程序', halign=Gtk.Align.START,
                              margin_start=40, margin_bottom=10, ellipsize=Pango.EllipsizeMode.END)
        header.add_overlay(self.hint)
        header.set_overlay_pass_through(self.hint, True)
        self.panel.pack_start(header, False, False, 0)
        self.scroll = Gtk.ScrolledWindow(can_focus=False, overlay_scrolling=True)
        self.scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        self.panel.pack_start(self.scroll, True, True, 0)
        self.tiles = Gtk.Grid(column_homogeneous=True, hexpand=True, valign=Gtk.Align.START)
        self.scroll.add(self.tiles)
        self.entry.connect('changed', self.filter)
        self.entry.connect('preedit-changed', self.preedit)
        self.entry.connect('activate', lambda *_: self.launch(max(0, self.index)))
        window.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
        window.connect('button-press-event', self.outside)
        window.connect('key-press-event', self.key)
        window.connect('size-allocate', self.resize)
        window.connect('notify::scale-factor', self.rescale)
        window.connect('destroy', self.cleanup)
        backdrop.show_all()
        self.entry.grab_focus()

    def prepare(self, rect, scale):
        self.viewport = rect.width, rect.height
        self.scale = scale
        self.render()

    def rescale(self, window, *_):
        if self.scale != window.get_scale_factor():
            self.scale = window.get_scale_factor()
            self.schedule()

    def reset(self):
        self.first_frame = None
        self.entry.reset_im_context()
        self.composing = False
        self.entry.set_text('')
        self.hint.set_text('搜索应用程序')
        self.hint.show()
        if 0 <= self.index < len(self.buttons):
            self.buttons[self.index].get_style_context().remove_class('chosen')
        self.index = -1
        self.scroll.get_vadjustment().set_value(0)

    def before_show(self):
        if self.pending:
            self.cleanup()
            self.render()

    def drawn(self, panel, cr):
        if self.first_frame is None and panel.get_opacity() and self.viewport:
            self.first_frame = GLib.get_monotonic_time()
        return False

    def can_toggle(self):
        # A second invocation can be queued while GTK is still loading icons.
        return self.first_frame is not None and GLib.get_monotonic_time() - self.first_frame >= 250_000

    def cleanup(self, *_):
        if self.pending:
            GLib.source_remove(self.pending)
            self.pending = 0

    def outside(self, window, event):
        widget = Gtk.get_event_widget(event)
        if widget and (widget == self.panel or widget.is_ancestor(self.panel)):
            return False
        r = self.panel.get_allocation()
        if not (r.x <= event.x < r.x+r.width and r.y <= event.y < r.y+r.height):
            window.hide()
            return True
        return False

    def resize(self, window, rect):
        size = rect.width, rect.height
        if min(size) > 100 and size != self.viewport:
            self.viewport = size
            self.schedule()

    def schedule(self, *_):
        if self.viewport and not self.pending:
            self.pending = GLib.idle_add(self.render, priority=GLib.PRIORITY_HIGH_IDLE)

    def preedit(self, entry, text):
        self.composing = bool(text)
        self.hint.set_visible(not text and not entry.get_text())

    def filter(self, entry):
        self.hint.set_text('搜索应用程序')
        self.hint.set_visible(not self.composing and not entry.get_text())
        term = entry.get_text().strip()
        # A single letter must match the same names before and after Backspace.
        if term and term.isascii():
            self.catalog.add_pinyin()
        self.items = self.catalog.search(term, apps_only=True, limit=None) if term else self.apps
        self.index = 0 if term and self.items else -1
        self.scroll.get_vadjustment().set_value(0)
        self.schedule()

    def render(self):
        self.pending = 0
        w, h, self.row, size = geometry(*self.viewport, len(self.items))
        self.entry.set_size_request(min(420, w - 2 * INSET), HEADER)
        self.panel.set_size_request(w, h)
        for child in self.tiles.get_children():
            child.destroy()
        self.buttons = []
        for i, item in enumerate(self.items):
            button = Gtk.Button(can_focus=False, hexpand=True)
            button.get_accessible().set_name(item.title)
            button.set_size_request(-1, self.row)
            content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8,
                              margin_top=max(4, (self.row - size - 48) // 2))
            content.pack_start(icon_for(item, size, self.scale), False, False, 0)
            content.pack_start(AppName(button, item.title), True, True, 0)
            button.add(content)
            button.connect('clicked', lambda _, n=i: self.launch(n))
            self.tiles.attach(button, i % COLUMNS, i // COLUMNS, 1, 1)
            self.buttons.append(button)
        if not self.items:
            self.tiles.attach(Gtk.Label(label='没有匹配的应用' if self.apps else '没有可显示的应用',
                                        height_request=self.row), 0, 0, COLUMNS, 1)
        elif len(self.items) < COLUMNS:
            for col in range(len(self.items), COLUMNS):
                self.tiles.attach(Gtk.Box(), col, 0, 1, 1)
        self.tiles.show_all()
        if self.index >= 0:
            self.select(self.index)
        self.panel.set_opacity(1)

    def select(self, index):
        if not self.buttons:
            return
        if 0 <= self.index < len(self.buttons):
            self.buttons[self.index].get_style_context().remove_class('chosen')
        self.index = min(max(index, 0), len(self.buttons) - 1)
        self.buttons[self.index].get_style_context().add_class('chosen')
        y = self.index // COLUMNS * self.row
        self.scroll.get_vadjustment().clamp_page(y, y + self.row)

    def key(self, window, event):
        key = event.keyval
        if key == Gdk.KEY_Escape:
            window.hide()
            return True
        if self.composing:
            return False
        if key in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            self.launch(max(0, self.index))
            return True
        steps = {Gdk.KEY_Right: 1, Gdk.KEY_Left: -1, Gdk.KEY_Down: COLUMNS, Gdk.KEY_Up: -COLUMNS}
        if key in (Gdk.KEY_Left, Gdk.KEY_Right) and self.entry.get_text():
            return False
        if key in steps:
            self.select(0 if self.index < 0 else self.index + steps[key])
            return True
        return False

    def launch(self, index):
        if not 0 <= index < len(self.items):
            return
        item = self.items[index]
        try:
            ctx = self.win.get_display().get_app_launch_context()
            ctx.set_timestamp(Gtk.get_current_event_time())
            if not item.value.launch([], ctx):
                raise OSError('无法启动应用')
        except (GLib.Error, OSError) as error:
            self.entry.set_text('')
            self.hint.set_text(str(error))
            return
        self.win.hide()


def build(window, plain=False):
    style()
    load_icon.cache_clear()
    return Grid(window)


if __name__ == '__main__':
    sys.exit(run('cosmic-app-grid', APP_ID, build))
