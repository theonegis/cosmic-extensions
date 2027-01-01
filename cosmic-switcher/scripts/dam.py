#!/usr/bin/env python3
"""Install into this machine's existing Desktop Appearance Manager. User files only."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
HOME = Path.home()
DAM = HOME / '.local/lib/desktop-appearance-manager'
sys.path.insert(0, str(DAM))
from dam import shortcuts, caps
from dam.engine import put

STATE = HOME / '.local/state/cosmic-switcher'
ACTIVE = STATE / 'active.json'
UNIT = 'cosmic-switcher.service'
BINARY = HOME / '.local/bin/cosmic-switcher'
SERVICE = HOME / '.config/systemd/user' / UNIT
BARS = SERVICE.with_suffix('.service.d') / 'frosted-bars.conf'
BARS_CONFIG = (ROOT / 'data/frosted-bars.conf').read_bytes()
PROFILE = HOME / shortcuts.PROFILE
CUSTOM = HOME / '.config/cosmic' / shortcuts.ENTRY
TEMPLATE = DAM / 'policy/dam-window-picker'
WRAPPER = HOME / '.local/bin/dam-window-picker'


def control(*args):
    subprocess.run(['systemctl', '--user', *args], check=True)


def installed_manifest():
    path = Path(json.loads(ACTIVE.read_text())['backup']) / 'manifest.json'
    entries = json.loads(path.read_bytes())
    if BINARY.is_symlink() or entries.get(str(BINARY.relative_to(HOME))) != digest(BINARY.read_bytes()):
        raise RuntimeError('Installed Switcher differs from the DAM restore manifest')
    return path, entries


def verify():
    installed_manifest()
    routes = []
    caps.window_keys(HOME, routes, caps.ORIGIN)
    outputs = {r['output_symbol'] for r in routes}
    if not {caps.ALT_MAPPED, caps.ALT_HOLD, caps.SUPER_TAB, caps.SUPER_HOLD} <= outputs:
        raise RuntimeError('DAM did not validate the keyboard aliases')
    if shortcuts.load(HOME)[-1] != 0 or TEMPLATE.read_bytes() != WRAPPER.read_bytes():
        raise RuntimeError('DAM policy differs from live configuration')
    control('is-active', UNIT)
    control('is-enabled', UNIT)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def update(binary):
    """Keep the original uninstall snapshot and the current shortcut policy."""
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise RuntimeError('Build cosmic-switcher before updating')
    verify()
    manifest, entries = installed_manifest()
    before, original = BINARY.read_bytes(), manifest.read_bytes()
    candidate = binary.read_bytes()
    if candidate == before:
        print('Switcher already up to date')
        return
    entries[str(BINARY.relative_to(HOME))] = digest(candidate)
    try:
        put(BINARY, candidate, 0o755)
        put(manifest, json.dumps(entries, indent=2).encode())
        control('restart', UNIT)
        verify()
    except BaseException:
        put(BINARY, before, 0o755)
        put(manifest, original)
        control('restart', UNIT)
        raise
    print('Updated', BINARY)


def bars(enabled):
    verify()
    if BARS.is_symlink() or (BARS.exists() and BARS.read_bytes() != BARS_CONFIG):
        raise RuntimeError(f'Keep locally edited {BARS}')
    if BARS.exists() == enabled:
        return
    if enabled:
        put(BARS, BARS_CONFIG)
    else:
        # Stop with the original drop-in loaded to restore the saved layout.
        control('stop', UNIT)
        BARS.unlink()
    control('daemon-reload')
    control('restart', UNIT)
    verify()


def restore():
    backup = Path(json.loads(ACTIVE.read_text())['backup'])
    files = json.loads((backup / 'manifest.json').read_text())
    for name, expected in files.items():
        path = HOME / name
        old = backup / name
        if path.is_symlink() or (path.exists() and digest(path.read_bytes()) != expected
                and not (old.exists() and old.read_bytes() == path.read_bytes())):
            raise RuntimeError(f'File changed since installation: {path}. Backup: {backup}')
    for path in (PROFILE, CUSTOM, TEMPLATE, WRAPPER):
        old = backup / path.relative_to(HOME)
        if path in (TEMPLATE, WRAPPER) and not old.exists():
            path.unlink(missing_ok=True)
        else:
            put(path, old.read_bytes(), old.stat().st_mode & 0o777)
    control('start', 'dam-caps.service', 'dam-keyboards.service')
    if SERVICE.exists():
        control('disable', '--now', UNIT)
    if BARS.is_file() and not BARS.is_symlink() and BARS.read_bytes() == BARS_CONFIG:
        BARS.unlink()
    for path in (SERVICE, BINARY):
        path.unlink(missing_ok=True)
    control('daemon-reload')
    ACTIVE.unlink()
    print('Restored from', backup)


def install(binary):
    if not hasattr(caps, 'ALT_HOLD'):
        raise RuntimeError('Install the DAM version supporting explicit Alt release first')
    if ACTIVE.exists() or BINARY.exists() or SERVICE.exists():
        raise RuntimeError('Existing installation detected. Restore it first.')
    if not os.access(binary, os.X_OK):
        raise RuntimeError('Build cosmic-switcher before installing')
    policy = (ROOT / 'data/dam-alt.ron').read_text()
    wrapper = (ROOT / 'data/dam-window-picker').read_bytes()
    changes = {
        BINARY: (binary.read_bytes(), 0o755),
        SERVICE: ((ROOT / 'data' / UNIT).read_bytes(), 0o644),
        TEMPLATE: (wrapper, 0o755), WRAPPER: (wrapper, 0o755),
    }
    for path, text in [(PROFILE, policy), (CUSTOM, policy.replace('@HOME@', str(HOME)))]:
        merged = shortcuts.merge(path.read_text(), text)[0]
        changes[path] = (merged.encode(), path.stat().st_mode & 0o777)
    if (any(p.is_symlink() for p in changes) or TEMPLATE.exists() != WRAPPER.exists()
            or (TEMPLATE.exists() and TEMPLATE.read_bytes() != WRAPPER.read_bytes())):
        raise RuntimeError('Expected regular files and matching DAM wrappers')
    backup = STATE / time.strftime('backup-%Y%m%d-%H%M%S')
    backup.mkdir(mode=0o700, parents=True)
    manifest = {}
    for path, (data, _) in changes.items():
        rel = path.relative_to(HOME)
        manifest[str(rel)] = digest(data)
        if path.exists():
            (backup / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, backup / rel)
    put(backup / 'manifest.json', json.dumps(manifest, indent=2).encode())
    put(ACTIVE, json.dumps({'backup':str(backup)}).encode())
    print('Backup:', backup, flush=True)
    try:
        for path, (data, mode) in changes.items():
            put(path, data, mode)
            if path == SERVICE:
                control('daemon-reload')
                control('enable', '--now', UNIT)
                control('is-active', UNIT)
        control('start', 'dam-caps.service', 'dam-keyboards.service')
        verify()
    except BaseException:
        restore()
        raise


if __name__ == '__main__':
    if sys.argv[1:] == ['restore']:
        restore()
    elif sys.argv[1:] in (['bars-on'], ['bars-off']):
        bars(sys.argv[1] == 'bars-on')
    elif sys.argv[1:] == ['verify']:
        verify()
    elif len(sys.argv) == 3 and sys.argv[1] in ('install', 'update'):
        binary = Path(sys.argv[2]).resolve()
        if binary != ROOT / 'target/release/cosmic-switcher':
            sys.exit('请通过 make install 或 make update 安装 Release 构建。')
        (update if sys.argv[1] == 'update' else install)(binary)
    else:
        sys.exit('Usage: dam.py install BINARY | update BINARY | verify | restore | bars-on | bars-off')
