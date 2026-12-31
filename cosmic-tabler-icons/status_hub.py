"""Prepare launcher artwork at install/maintenance time, outside the applet."""
from pathlib import Path
import io
import json
import re

from maintain import atomic, digest

PROGRAM = 'cosmic-ext-applet-status-hub'
APP = 'io.github.marcelogomes90.' + PROGRAM
THEME = 'Colloid-Tabler'


def key(value):
    value = (value or '').strip().removesuffix('.desktop')
    if (re.fullmatch(r'[\w +.-]+', value) and len(value.encode()) <= 128
            and not value.startswith('.') and not value.lower().startswith(('fcitx', 'org.fcitx', 'wowtype', 'rime', 'ibus'))):
        return value.translate(str.maketrans('ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz'))


def artwork(path):
    import gi
    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf
    from PIL import Image

    buf = GdkPixbuf.Pixbuf.new_from_file_at_scale(str(path), 256, 256, True)
    mode = 'RGBA' if buf.get_has_alpha() else 'RGB'
    image = Image.frombytes(mode,
                            (buf.get_width(), buf.get_height()), buf.get_pixels(),
                            'raw', mode, buf.get_rowstride()).convert('RGBA')
    bounds = image.getchannel('A').point(lambda x: 255 if x >= 128 else 0).getbbox()
    if not bounds:
        raise ValueError('empty icon')
    # Centre the visible shape, leaving the same 4/64 margin as Colloid.
    l, t, r, b = bounds
    span = max(r-l, b-t) * 64/56
    square = image.transform((128, 128), Image.Transform.EXTENT,
                             ((r+l-span)/2, (t+b-span)/2, (r+l+span)/2, (t+b+span)/2),
                             Image.Resampling.BICUBIC)
    data = io.BytesIO()
    square.save(data, 'PNG')
    return data.getvalue()


def launchers():
    import gi
    gi.require_version('Gtk', '4.0')
    from gi.repository import Gio, Gtk

    theme = Gtk.IconTheme.new()
    theme.set_theme_name(THEME)
    matches = {}
    for app in sorted(Gio.AppInfo.get_all(), key=lambda a: a.get_id() or ''):
        if not app.get_id() or not app.should_show() or not hasattr(app, 'get_string'):
            continue
        icon = app.get_string('Icon') or ''
        if not icon or icon.endswith('-symbolic'):
            continue
        if icon.startswith('/'):
            path = Path(icon)
        else:
            if not theme.has_icon(icon):
                continue
            file = theme.lookup_icon(icon, [], 128, 1, Gtk.TextDirection.NONE, Gtk.IconLookupFlags(0)).get_file()
            if not file or not file.get_path():
                continue
            path = Path(file.get_path())
        if not path.is_file():
            continue
        for rank, value in enumerate((app.get_id(), app.get_startup_wm_class(), icon,
                                      app.get_string('Name'), app.get_name())):
            name = key(value)
            if name and (name not in matches or matches[name][0] > rank):
                matches[name] = rank, path
    for alias, app in [('bilimusic-desktop', 'bilimusic'), ('qing', 'wps-office-prometheus')]:
        if app in matches:
            matches.setdefault(alias, matches[app])
    return {k: v[1] for k, v in matches.items()}


def sync(dest):
    from gi.repository import GLib
    icons = dest/'launcher-icons'
    icons.mkdir(parents=True, exist_ok=True)
    state = dest/'icons.json'
    previous = json.loads(state.read_text()) if state.exists() else {}
    stamps, rendered, current = {}, {}, {}
    for name, src in launchers().items():
        target = icons/(name+'.png')
        try:
            if src not in stamps:
                stamps[src] = digest(src)
            if previous.get(name) != stamps[src] or not target.is_file():
                if src not in rendered:
                    rendered[src] = artwork(src)
                atomic(target, rendered[src])
            current[name] = stamps[src]
        except (GLib.Error, OSError, ValueError) as error:
            print('Status Hub:', name, error)
    if not current:
        raise ValueError('No application artwork available')
    for name in previous.keys() - current.keys():
        if key(name) == name:
            (icons/(name+'.png')).unlink(missing_ok=True)
    if previous != current:
        atomic(state, json.dumps(current, sort_keys=True).encode())
    print('Status Hub:', len(current), 'launcher names,', len(rendered), 'icons refreshed')


def remove(dest):
    state = dest/'icons.json'
    if not state.is_file():
        return
    for name in json.loads(state.read_text()):
        if key(name) == name:
            (dest/'launcher-icons'/(name+'.png')).unlink(missing_ok=True)
    for file in (state, dest/'manifest.sha256', dest/PROGRAM):
        file.unlink(missing_ok=True)
    for directory in (dest/'launcher-icons', dest):
        if directory.is_dir() and not any(directory.iterdir()):
            directory.rmdir()
