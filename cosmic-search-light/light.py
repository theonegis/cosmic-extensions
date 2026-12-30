#!/usr/bin/python3
"""COSMIC Search Light — a resident Wayland overlay."""
import ctypes as C
import os
from pathlib import Path
import shutil
import subprocess
import sys

import gi
gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
from gi.repository import Gtk, Gdk, Gio, GLib, Pango

from resident import run
from appearance import PANEL_RADIUS, style
from frequent import DEFAULT_COUNT, MAX_COUNT, FrequentApps
from search import Catalog, MODES, Result, calculate, command, file_command, file_results, parse

APP_ID = 'io.github.theonegis.CosmicSearchLight'
ROW_HEIGHT = 54


def native(widget):
    pointer = C.pythonapi.PyCapsule_GetPointer
    pointer.argtypes = [C.py_object, C.c_char_p]
    pointer.restype = C.c_void_p
    return C.c_void_p(pointer(widget.__gpointer__, None))


def attach_frost(panel):
    if os.environ.get('COSMIC_SEARCH_LIGHT_BLUR') == '0':
        return None
    root = Path(__file__).resolve().parent
    path = root / 'frost.so'
    if not path.exists():
        path = root / 'build/frost.so'
    try:
        lib = C.CDLL(str(path))
        lib.frost_attach.argtypes = [C.c_void_p, C.c_int]
        lib.frost_attach.restype = None
    except (OSError, AttributeError):
        # Keep the original opaque style on systems without the native bridge.
        return None
    lib.frost_attach(native(panel), PANEL_RADIUS)
    return lib


def layer(window):
    # Pop!_OS ships the GTK3 runtime without its optional GI typelib.
    lib = C.CDLL('libgtk-layer-shell.so.0')
    if not lib.gtk_layer_is_supported():
        raise RuntimeError('需要支持 layer-shell 的 Wayland 会话')
    win = native(window)
    lib.gtk_layer_init_for_window(win)
    lib.gtk_layer_set_namespace(win, b'cosmic-search-light')
    lib.gtk_layer_set_layer(win, 3)  # overlay
    lib.gtk_layer_set_keyboard_mode(win, 1)  # exclusive while visible
    lib.gtk_layer_set_exclusive_zone(win, -1)
    for edge in range(4):
        lib.gtk_layer_set_anchor(win, edge, 1)


def picture(icon, size):
    if isinstance(icon, str):
        icon = Gio.ThemedIcon.new_with_default_fallbacks(icon)
    image = Gtk.Image.new_from_gicon(icon, Gtk.IconSize.DIALOG)
    image.set_pixel_size(size)
    return image


def label(name, text, end=False):
    widget = Gtk.Label(name=name, label=text, xalign=0)
    widget.set_single_line_mode(True)
    if end:
        widget.set_ellipsize(Pango.EllipsizeMode.MIDDLE if name == 'detail' else Pango.EllipsizeMode.END)
        widget.set_max_width_chars(36)
    return widget


class Light:
    def __init__(self, window, preview=False, frost=True):
        self.window = window
        self.catalog = Catalog()
        self.frequent = FrequentApps(self.catalog.applications)
        self.selected = 'all'
        self.picking = self.composing = False
        self.timer = self.job = None
        self.items = []
        self.index = 0
        self.limit = DEFAULT_COUNT if preview else 1
        window.set_name('search-light')
        window.set_decorated(False)
        window.set_title('COSMIC Search Light')
        if not preview:
            window.set_visual(window.get_screen().get_rgba_visual())
            layer(window)
            self.viewport = None
            window.connect('size-allocate', self.layout)
            window.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
            window.connect('button-press-event', self.outside)
        window.connect('destroy', lambda *_: self.stop_search())
        outer = Gtk.Box(name='search-backdrop', orientation=Gtk.Orientation.VERTICAL)
        window.add(outer)
        self.panel = Gtk.Box(name='panel', orientation=Gtk.Orientation.VERTICAL, halign=Gtk.Align.CENTER)
        self.panel.set_size_request(648, -1)
        if not preview:
            self.panel.set_opacity(0)
        outer.pack_start(self.panel, False, False, 0)
        head = Gtk.Box(name='head', spacing=12)
        self.panel.pack_start(head, False, False, 0)
        self.choose = Gtk.Button(name='choose', can_focus=False, valign=Gtk.Align.CENTER)
        self.choose.get_accessible().set_name('选择搜索范围')
        self.choose.set_tooltip_text('选择搜索范围  Tab')
        icons = Gtk.Box(spacing=4)
        self.icon = picture(MODES['all'][1], 24)
        icons.add(self.icon)
        icons.add(picture('pan-down-symbolic', 12))
        self.choose.add(icons)
        self.choose.connect('clicked', self.toggle_modes)
        head.pack_start(self.choose, False, False, 0)
        self.entry = Gtk.Entry(has_frame=False, width_chars=5, max_length=2048)
        self.entry.get_accessible().set_name('搜索')
        self.entry.connect('changed', self.changed)
        self.entry.connect('key-press-event', self.key)
        self.entry.connect('preedit-changed', self.preedit)
        self.entry.connect('activate', lambda *_: self.activate(self.index))
        head.pack_start(self.entry, True, True, 0)
        self.hint = label('key', 'Tab')
        self.hint.set_valign(Gtk.Align.CENTER)
        head.pack_end(self.hint, False, False, 0)
        self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.panel.pack_start(self.body, False, False, 0)
        self.body.add(Gtk.Separator(name='rule'))
        self.status = label('status', '', True)
        self.status.set_xalign(0.5)
        self.body.add(self.status)
        self.scroll = Gtk.ScrolledWindow()
        self.scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        self.scroll.set_can_focus(False)
        self.body.add(self.scroll)
        self.rows = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE, activate_on_single_click=True)
        self.rows.connect('row-activated', lambda box, row: self.activate(row.get_index()))
        self.scroll.add(self.rows)
        self.options = Gtk.Box(name='options', spacing=8)
        self.options.pack_start(label('name', '常用应用数量', True), True, True, 0)
        self.less = self.count_button('−', '减少常用应用数量', -1)
        self.count = label('name', '')
        self.count.set_width_chars(2)
        self.count.set_xalign(0.5)
        self.options.add(self.count)
        self.more = self.count_button('+', '增加常用应用数量', 1)
        self.options.set_tooltip_text('← → 调整数量，设为 0 关闭常用应用')
        self.adjust_count(0)
        self.body.add(self.options)
        if not preview and frost:
            self.frost = attach_frost(self.panel)
        outer.show_all()
        self.changed()
        self.entry.grab_focus()

    def prepare(self, rect, scale):
        self.viewport = rect.width, rect.height
        self.position()

    def reset(self):
        self.stop_search()
        self.entry.reset_im_context()
        self.composing = False
        self.selected = 'all'
        if self.entry.get_text():
            self.entry.set_text('')
        else:
            self.changed()

    def before_show(self):
        # The user can edit or clear frequency data while the panel is hidden.
        self.frequent = FrequentApps(self.catalog.applications)
        self.adjust_count(0)
        if self.frequent.suggestions() != self.items:
            self.changed()

    def can_toggle(self):
        return True

    def count_button(self, text, title, delta):
        button = Gtk.Button(label=text, can_focus=False, name='step')
        button.get_accessible().set_name(title)
        button.connect('clicked', lambda *_: self.adjust_count(delta))
        self.options.add(button)
        return button

    def adjust_count(self, delta):
        try:
            self.frequent.set_count(self.frequent.count + delta)
        except OSError:
            self.status.set_text('无法保存常用应用数量')
            self.status.show()
            return
        self.status.hide()
        self.count.set_text(str(self.frequent.count))
        self.less.set_sensitive(self.frequent.count > 0)
        self.more.set_sensitive(self.frequent.count < MAX_COUNT)

    def layout(self, window, rect):
        if rect.height < 100 or self.viewport == (rect.width, rect.height):
            return
        self.viewport = rect.width, rect.height
        GLib.idle_add(self.position)

    def position(self):
        # A resize request from size-allocate itself is ignored by GTK.
        w, h = self.viewport
        width = max(250, min(648, w - 48))
        if self.panel.get_size_request().width != width:
            self.panel.set_size_request(width, -1)
        top = max(16, min(round(h * 0.30), h - DEFAULT_COUNT * ROW_HEIGHT - 116))
        if self.panel.get_margin_top() != top:
            self.panel.set_margin_top(top)
        self.panel.set_opacity(1)
        limit = max(1, (h - top - 116) // ROW_HEIGHT)
        if limit != self.limit:
            self.limit = limit
            self.resize_results()

    def outside(self, window, event):
        widget = Gtk.get_event_widget(event)
        if widget is not None and (widget == self.panel or widget.is_ancestor(self.panel)):
            return False
        r = self.panel.get_allocation()
        if not (r.x <= event.x < r.x+r.width and r.y <= event.y < r.y+r.height):
            window.hide()
            return True
        return False

    def preedit(self, entry, text):
        self.composing = bool(text)

    def key(self, entry, event):
        k = event.keyval
        if k == Gdk.KEY_space and event.state & Gdk.ModifierType.MOD1_MASK:
            self.window.hide()
        elif self.composing:
            return False
        elif k == Gdk.KEY_Escape:
            if self.picking:
                self.toggle_modes()
            elif entry.get_text():
                entry.set_text('')
            else:
                self.window.hide()
        elif k in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
            self.toggle_modes()
        elif self.picking and k in (Gdk.KEY_Left, Gdk.KEY_Right):
            self.adjust_count(1 if k == Gdk.KEY_Right else -1)
        elif k in (Gdk.KEY_Down, Gdk.KEY_Up, Gdk.KEY_KP_Down, Gdk.KEY_KP_Up):
            self.select(self.index + (1 if k in (Gdk.KEY_Down, Gdk.KEY_KP_Down) else -1))
        else:
            return False
        return True

    def toggle_modes(self, *_):
        self.entry.grab_focus()
        if self.picking:
            self.changed()
            return
        self.stop_search()
        self.picking = True
        self.choose.get_style_context().add_class('active')
        mode, _ = parse(self.entry.get_text(), self.selected)
        items = [Result(title, '✓' if key == mode else hint, icon, 'mode', key)
                 for key, (title, icon, hint) in MODES.items()]
        self.render(items)
        self.select(list(MODES).index(mode))

    def stop_search(self):
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = None
        if self.job:
            job, self.job = self.job, None
            job.force_exit()

    def changed(self, *_):
        self.stop_search()
        self.picking = False
        self.choose.get_style_context().remove_class('active')
        mode, query = parse(self.entry.get_text(), self.selected)
        title, icon, _ = MODES[mode]
        self.icon.set_from_icon_name(icon, Gtk.IconSize.DIALOG)
        self.icon.set_pixel_size(24)
        self.entry.set_placeholder_text('搜索应用、文件或计算…' if mode == 'all' else title)
        self.hint.set_text('Tab' if mode == 'all' else title)
        if not query:
            self.render(self.frequent.suggestions() if mode in ('all', 'apps') else [], suggested=True)
            return
        items, status = [], '没有找到匹配的结果'
        if mode == 'run':
            try:
                items.append(Result(query, '运行命令', icon, 'run', command(query)))
            except (ValueError, RuntimeError):
                status = '请检查命令与引号'
        if mode in ('all', 'calc'):
            try:
                answer = calculate(query)
                items.append(Result(answer, '回车复制', MODES['calc'][1], 'copy', answer))
            except (ValueError, ArithmeticError, SyntaxError, RecursionError):
                status = '请输入有效的算式' if mode == 'calc' else status
        if mode in ('apps', 'all'):
            items.extend(self.catalog.search(query, mode == 'apps'))
        if mode == 'files' or (mode == 'all' and not any(i.kind == 'copy' for i in items)):
            self.timer = GLib.timeout_add(120 if mode == 'files' else 220, self.find, query, items)
            status = '正在搜索文件…'
        self.render(items, status)

    def find(self, query, initial):
        self.timer = None
        try:
            self.job = Gio.Subprocess.new(file_command(query), Gio.SubprocessFlags.STDOUT_PIPE |
                                          Gio.SubprocessFlags.STDERR_SILENCE)
            self.job.communicate_async(None, None, self.found, initial)
        except (ValueError, RuntimeError, GLib.Error):
            self.render(initial, '请检查文件名、目录和 fd-find')
        return False

    def found(self, job, result, initial):
        try:
            _, data, _ = job.communicate_finish(result)
        except GLib.Error:
            data = None
        if self.job != job:
            return
        self.job = None
        if not data or not job.get_successful():
            if not initial:
                self.render([], '无法搜索，请检查目录或表达式')
            return
        files = list(file_results(data.get_data()))
        if not files and not initial:
            self.render([], '没有找到匹配的结果')
        elif files:
            self.render(initial + files, keep=True)

    def resize_results(self):
        limit = self.limit if self.suggested else min(6, self.limit)
        if self.picking:
            limit = max(1, limit - 1)
        self.scroll.set_min_content_height(min(len(self.items), limit) * ROW_HEIGHT)

    def render(self, items, status='', keep=False, suggested=False):
        self.suggested = suggested
        self.options.set_visible(self.picking)
        old = self.index if keep else 0
        for child in self.rows.get_children():
            child.destroy()
        self.items = items
        self.status.set_text(status if not items else '')
        self.status.set_visible(bool(status) and not items)
        self.scroll.set_visible(bool(items))
        self.body.set_visible(bool(items or status))
        for item in items:
            row = Gtk.ListBoxRow(can_focus=False)
            box = Gtk.Box(spacing=12, margin_start=13, margin_end=15)
            box.set_size_request(-1, ROW_HEIGHT)
            row.add(box)
            mode = item.kind == 'mode'
            image = picture(item.icon, 22 if mode else 32)
            if mode:
                image.set_name('mode')
            box.pack_start(image, False, False, 0)
            text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER)
            text.add(label('name', item.title, True))
            if item.detail:
                text.add(label('detail', item.detail, True))
            box.pack_start(text, True, True, 0)
            box.pack_start(label('source', item.source), False, False, 0)
            row.enter = label('enter', '↵')
            box.pack_end(row.enter, False, False, 0)
            self.rows.add(row)
        self.rows.show_all()
        self.resize_results()
        if not keep:
            self.scroll.get_vadjustment().set_value(0)
        self.select(old)

    def select(self, index):
        if not self.items:
            return
        self.index = index % len(self.items)
        for i, row in enumerate(self.rows.get_children()):
            ctx = row.get_style_context()
            if i == self.index:
                ctx.add_class('chosen')
            else:
                ctx.remove_class('chosen')
            row.enter.set_opacity(1 if i == self.index else 0)
        y = self.index * ROW_HEIGHT
        self.scroll.get_vadjustment().clamp_page(y, y + ROW_HEIGHT)

    def activate(self, index):
        if not self.items or not 0 <= index < len(self.items):
            return
        item = self.items[index]
        value = item.value
        if item.kind == 'mode':
            _, query = parse(self.entry.get_text(), self.selected)
            self.selected = value
            if self.entry.get_text() != query:
                self.entry.set_text(query)
            else:
                self.changed()
            self.entry.grab_focus()
            self.entry.set_position(-1)
            return
        try:
            context = self.window.get_display().get_app_launch_context()
            context.set_timestamp(Gtk.get_current_event_time())
            if item.kind == 'app':
                if not value.launch([], context):
                    raise OSError('无法启动应用')
                # Opening a suggestion must not reinforce its own ranking.
                if not self.suggested:
                    self.frequent.record(value.get_id())
            elif item.kind == 'file':
                Gio.AppInfo.launch_default_for_uri(value.as_uri(), context)
            elif item.kind == 'run':
                subprocess.Popen(value, cwd=Path.home(), start_new_session=True,
                                 stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            elif item.kind == 'copy':
                if not shutil.which('wl-copy'):
                    raise FileNotFoundError('需要 wl-clipboard')
                subprocess.run(['wl-copy'], input=value.encode(), timeout=2, check=True)
        except (OSError, subprocess.SubprocessError, GLib.Error, ValueError) as error:
            self.stop_search()
            self.render([], str(error))
            return
        self.window.hide()


def build(window, plain=False):
    return Light(window, frost=style() and not plain)


if __name__ == '__main__':
    sys.exit(run('cosmic-search-light', APP_ID, build))
