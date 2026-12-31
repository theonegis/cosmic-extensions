"""Prepare launcher artwork at install/maintenance time, outside the applet."""
from pathlib import Path
import os
import signal
import subprocess
import sys
import tempfile
import io
import json
import re

from maintain import LIB, RECIPE, atomic, digest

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
    for name in json.loads(state.read_text()) if state.is_file() else ():
        if key(name) == name:
            (dest/'launcher-icons'/(name+'.png')).unlink(missing_ok=True)
    for file in (state, dest/'manifest.sha256', dest/'ready.json', dest/PROGRAM):
        file.unlink(missing_ok=True)
    for directory in (dest/'launcher-icons', dest):
        if directory.is_dir() and not any(directory.iterdir()):
            directory.rmdir()


BUILD_FILES = ('status-hub/build', 'status-hub/primary.patch', 'status-hub/launcher.rs')
ERRORS = (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError)


def info(option, ref):
    return subprocess.check_output(['/usr/bin/flatpak', 'info', option, ref],
                                   text=True, timeout=10).strip()


def source(manifest):
    # Dependencies in flatpak-cargo/ also have git commits. Never build those
    # as the app, or execute commands/URLs supplied by the manifest.
    if manifest['id'] != APP or manifest['command'] != PROGRAM:
        raise ValueError('Unexpected Status Hub application or command')
    module, = (m for m in manifest['modules'] if m['name'] == PROGRAM)
    repo, = (s for s in module['sources'] if s['type'] == 'git' and not s.get('dest'))
    if (repo['url'].removesuffix('.git') != 'https://github.com/marcelogomes90/' + PROGRAM
            or not re.fullmatch('[0-9a-f]{40}', repo['commit'])):
        raise ValueError('Unknown Status Hub source or revision')
    return repo['commit']


def deployment():
    app = Path(info('--show-location', APP))
    runtime = Path(info('--show-location', info('--show-runtime', APP)))
    manifest = app/'files/manifest.json'
    return dict(app=str(app), runtime=str(runtime), manifest=digest(manifest),
                commit=source(json.loads(manifest.read_bytes())),
                recipe={name: digest(RECIPE/name) for name in BUILD_FILES})


def valid(dest, current=None):
    try:
        data = json.loads((dest/'ready.json').read_bytes())
        return (data['deployment'] == (current or deployment()) and os.access(dest/PROGRAM, os.X_OK)
                and data['sha256'] == digest(dest/PROGRAM))
    except ERRORS:
        return False


def publish(stage, dest, current):
    binary = stage/PROGRAM
    record = dict(deployment=current, sha256=digest(binary))
    if deployment() != current:
        raise ValueError('Status Hub changed during build, refusing stale binary')
    dest.mkdir(parents=True, exist_ok=True)
    atomic(dest/PROGRAM, binary, 0o755)
    atomic(dest/'ready.json', json.dumps(record, sort_keys=True).encode())
    (dest/'manifest.sha256').unlink(missing_ok=True)


def build(dest, current):
    print('Building Status Hub', current['commit'], flush=True)
    with tempfile.TemporaryDirectory(dir=LIB, prefix='hub-') as tmp:
        subprocess.run(['/bin/bash', RECIPE/BUILD_FILES[0], current['commit'],
                        current['runtime'], tmp], check=True)
        publish(Path(tmp), dest, current)
    print('Published Status Hub', current['commit'])


def maintain(dest):
    try:
        info('--show-location', APP)
    except (FileNotFoundError, subprocess.CalledProcessError):
        print('Status Hub is not installed, skipping')
        return
    sync(dest)
    current = deployment()
    if valid(dest, current):
        print('Verified Status Hub', current['commit'], '— no rebuild needed')
    else:
        build(dest, current)


def managed(env):
    return {b'COSMIC_PANEL_NAME=Panel', b'FLATPAK_ID=' + APP.encode(),
            b'XDG_DATA_HOME=' + os.fsencode(Path.home()/'.var/app'/APP/'data/tabler')} <= set(env)


def refresh(dest):
    # Only the dedicated top-bar instance, including a fallback running in /app.
    binary = dest/PROGRAM
    original = '/app/bin/' + PROGRAM
    try:
        info('--show-location', APP)
    except (OSError, subprocess.SubprocessError):
        return
    patched = valid(dest)
    for proc in Path('/proc').glob('[0-9]*'):
        try:
            if proc.stat().st_uid != os.getuid() or (proc/'comm').read_text().strip() != PROGRAM[:15]:
                continue
            fd = os.pidfd_open(int(proc.name))
            try:
                exe = proc/'exe'
                path = os.readlink(exe).removesuffix(' (deleted)')
                if path not in (original, str(binary)) or not managed((proc/'environ').read_bytes().split(b'\0')):
                    continue
                if (patched and exe.samefile(binary)) or (not patched and path == original):
                    continue
                signal.pidfd_send_signal(fd, signal.SIGTERM)
                print('Reloaded Status Hub', proc.name, 'patched' if patched else 'original')
            finally:
                os.close(fd)
        except OSError:
            continue


if __name__ == '__main__':
    if sys.argv[1:] == ['--valid']:
        sys.exit(0 if valid(LIB/'status-hub') else 1)
    if sys.argv[1:] == ['--stage']:
        LIB.mkdir(parents=True, exist_ok=True)
        build(RECIPE/'build/status-bin', deployment())
    else:
        sys.exit('Expected --valid or --stage')
