#!/usr/bin/python3 -B
"""Normalize named and absolute application icons in this user's theme."""
import argparse
import base64
from contextlib import nullcontext
import launchers
import configparser
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import tomllib

VERSION = 1
SUFFIXES = ('.svg', '.png', '.webp', '.jpg', '.jpeg', '.ico', '.bmp', '.xpm')
THEMES = ('Colloid', 'Colloid-Light', 'Colloid-Dark')
NAME = re.compile(r'[\w+@-][\w+@. -]{0,200}')
RENDERER = Path(__file__).resolve().with_name('normalize.py')


def refresh_dock(home):
    """Only the panel-supervised Dock list caches the old desktop entries."""
    display = os.getenv('WAYLAND_DISPLAY')
    if (home != Path.home() or not display or
            'COSMIC' not in os.getenv('XDG_CURRENT_DESKTOP', '').upper().split(':')):
        return
    for proc in Path('/proc').glob('[0-9]*'):
        try:
            if proc.stat().st_uid != os.getuid() or proc.joinpath('comm').read_bytes() != b'cosmic-app-list\n':
                continue
            # Pin the process before checking its identity and sending SIGTERM.
            fd = os.pidfd_open(int(proc.name))
            try:
                if proc.stat().st_uid != os.getuid() or proc.joinpath('comm').read_bytes() != b'cosmic-app-list\n':
                    continue
                env = (proc/'environ').read_bytes().split(b'\0')
                if (b'COSMIC_PANEL_NAME=Dock' not in env or
                        b'WAYLAND_DISPLAY=' + os.fsencode(display) not in env):
                    continue
                parent = (proc/'status').read_text().split('PPid:')[1].split()[0]
                if (proc.parent/parent/'comm').read_bytes() != b'cosmic-panel\n':
                    continue
                signal.pidfd_send_signal(fd, signal.SIGTERM)
                print('已请求 COSMIC 面板重新加载 Dock 应用列表', proc.name)
            finally:
                os.close(fd)
        except (FileNotFoundError, ProcessLookupError):
            continue
        except OSError as exc:
            print('无法刷新 Dock', proc.name, exc, file=sys.stderr)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def checked_read(path):
    if not path.is_file() or not 0 < path.stat().st_size <= 8 << 20:
        raise ValueError('资源过大或无效')
    return path.read_bytes()


def atomic(path, data, *, create=False):
    if path.is_symlink():
        raise ValueError('不改写符号链接')
    with tempfile.TemporaryDirectory(dir=path.parent) as work:
        tmp = Path(work)/'new'
        tmp.write_bytes(data)
        tmp.chmod(0o644 if path.suffix in ('.png','.svg') else 0o600)
        if create:
            os.link(tmp, path)  # Never replace an existing theme or user asset.
        else:
            tmp.replace(path)


def render(data, vector):
    p = subprocess.run([sys.executable, '-IB', str(RENDERER), 'svg' if vector else 'bitmap'],
                       input=data, capture_output=True, timeout=9)
    if p.returncode:
        raise ValueError(p.stderr.decode(errors='replace').strip()[:120] or '渲染器异常退出')
    return p.stdout


def eligible(data):
    doc = configparser.ConfigParser(interpolation=None, strict=False, delimiters=('=',))
    doc.optionxform = str
    doc.read_string(data.decode())
    d = doc['Desktop Entry']
    if d.get('Type') != 'Application' or not d.get('Exec') or any(
            d.get(k,'').lower()=='true' for k in ('Hidden','NoDisplay','X-CosmicApplet')):
        return ''
    return d.get('Icon','').strip()


def discover(roots, excluded, local, records, backup, managed, selected):
    """Resolve original entries beneath our own system overrides."""
    found, fixed, protected = {}, {}, set()
    paths = {}
    for root in [local.parent, *roots]:
        for path in sorted((root/'applications').glob('*.desktop')):
            key = path.stem
            if not NAME.fullmatch(key) or key.startswith('local.Colloid.'):
                continue
            prev = records.get(key)
            if prev and not prev['personal'] and path.parent == local:
                continue
            paths.setdefault(key, path)
    for key,path in paths.items():
        if key in excluded:
            continue
        try:
            if key in records:
                entry = launchers.inspect(key, path, local/path.name, records[key], backup)
                name = eligible(entry.data)
            else:
                name = eligible(launchers.read(path))
            if (name.startswith('/') or selected.get(key) == name) and key not in managed:
                if key not in records:
                    entry = launchers.inspect(key, path, local/path.name, None, backup)
                fixed[key] = entry
            elif NAME.fullmatch(name) and not name.endswith('-symbolic'):
                found.setdefault(name, []).append(key)
        except (configparser.Error, UnicodeError, OSError, KeyError, ValueError) as exc:
            if key in records and records[key]['personal']:
                protected.add(key)
            if key in records or isinstance(exc, ValueError):
                print('跳过启动项', key, exc)
    return found, fixed, protected


def originals(roots, names):
    """Visible hicolor exports first, then pixmaps. Prefer vectors and high-res artwork."""
    candidates = {}
    for root in roots:
        icons = root/'icons/hicolor'
        for folder in sorted(icons.glob('*/apps')):
            size = re.fullmatch(r'(\d{1,5})x\d{1,5}(?:@(\d{1,2})x?)?', folder.parent.name)
            pixels = int(size[1])*int(size[2] or 1) if size else 0
            for name in names:
                for ext in SUFFIXES:
                    p = folder/(name+ext)
                    if p.is_file():
                        candidates.setdefault(name, []).append(((ext=='.svg', pixels), p))
        for folder in (root/'icons', root/'pixmaps'):
            for name in names:
                for ext in SUFFIXES:
                    p = folder/(name+ext)
                    if p.is_file():
                        candidates.setdefault(name, []).append(((ext=='.svg',0), p))
    return {key: max(items, key=lambda v:v[0])[1] for key,items in candidates.items()}


class Extension:
    def __init__(self, home, roots=None):
        self.home = home
        self.state = home/'.local/state/unite-app-icons'
        self.db = self.state/'manifest.json'
        self.icons = home/'.local/share/icons'
        self.roots = roots or [home/'.local/share', home/'.local/share/flatpak/exports/share',
                                Path('/var/lib/flatpak/exports/share'), Path('/usr/local/share'),
                                Path('/usr/share'), Path('/var/lib/snapd/desktop')]
        self.themes = [self.icons/n for n in THEMES if (self.icons/n/'index.theme').is_file()]
        self.dest = (self.icons/'Colloid/apps/scalable').resolve()
        self.changed = False

    def native(self, names):
        # Colloid, Colloid-Light and Colloid-Dark share apps/scalable on this system.
        dirs = set()
        for t in self.themes:
            for line in (t/'index.theme').read_text().splitlines():
                if line.startswith('Directories='):
                    for d in line.partition('=')[2].split(','):
                        folder = (t/d).resolve()
                        if folder.is_relative_to(self.icons) and folder.is_dir():
                            dirs.add(folder)
        native = set()
        for d in dirs | {self.dest}:
            for filename in os.listdir(d):
                name, _, ext = filename.rpartition('.')
                if name in names and ext in ('png','svg','xpm') and not (
                        d == self.dest and self.owned.get(name,{}).get('file') == filename):
                    native.add(name)
        return native

    def remove(self, name):
        row = self.owned[name]
        path = self.dest/row['file']
        if path.is_symlink() or (path.exists() and digest(checked_read(path)) != row['hash']):
            print('保留外部修改',name)
        elif path.exists():
            print('撤销',name)
            if not self.preview:
                path.unlink()
                self.changed = True
        if not self.preview:
            del self.owned[name]

    def adapt(self, name, apps, source, *, dam=False):
        row = self.owned.get(name)
        data = checked_read(source)
        vector = source.suffix.lower()=='.svg'
        target = self.dest/(name+('.svg' if vector or dam else '.png'))
        fingerprint = digest(data)
        if row:
            old = self.dest/row['file']
            if old.is_symlink() or (old.exists() and digest(checked_read(old)) != row['hash']):
                print('保留外部修改',name)
                return
            if old == target and old.exists() and row['input']==fingerprint and row['version']==VERSION:
                row.update(apps=apps, source=str(source))
                return
        output = render(data, vector)
        if not output:
            if row:
                self.remove(name)
            print('已合适', name)
            return
        if dam and not vector:
            # DAM resolves apps/scalable/<desktop ID>.svg. Keep all raster pixels
            # in a lossless PNG embedded in the same way as Colloid's own artwork.
            output = (b'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
                      b'width="64" height="64" viewBox="0 0 512 512"><image width="512" height="512" '
                      b'xlink:href="data:image/png;base64,' + base64.b64encode(output) + b'"/></svg>')
        print('适配', ', '.join(apps), source.name, '→', target.name)
        if self.preview:
            return
        if row and old != target:
            self.remove(name)
        if target.exists() or target.is_symlink():
            if not row or target!=old or digest(checked_read(target))!=row['hash']:
                raise ValueError('已存在其他图标')
        atomic(target, output, create=not target.exists())
        self.owned[name] = dict(file=target.name, apps=apps, source=str(source),
                                input=fingerprint, hash=digest(output), version=VERSION)
        self.changed = True

    def run(self, action, manager=None):
        self.state.mkdir(parents=True, exist_ok=True, mode=0o700)
        with (self.state/'lock').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            dam = self.home/'.local/lib/desktop-appearance-manager'
            if (manager is None and action != 'status' and self.home == Path.home()
                    and (dam/'dam/engine.py').is_file()):
                sys.path.insert(0, str(dam))
                try:
                    from dam.engine import Manager
                    manager = Manager()
                finally:
                    sys.path.pop(0)
            with manager.locked() if manager else nullcontext():
                self.sync(action, manager)

    def sync(self, action, manager=None):
        self.preview = action=='check'
        self.changed = False
        state = json.loads(self.db.read_text()) if self.db.is_file() else {}
        self.owned = state.setdefault('icons',{})
        records = state.setdefault('launchers',{})
        launcher_changed = False
        for key, record in records.items():
            if not NAME.fullmatch(key) or (record['personal'] and not re.fullmatch(
                    '[a-f0-9]{64}',record['backup'])):
                raise ValueError('启动项记录无效')
        for name,row in self.owned.items():
            if not NAME.fullmatch(name) or row['file'] not in (name+'.svg', name+'.png'):
                raise ValueError('图标记录无效')
        if action=='status':
            print('已启用' if state.get('enabled',True) else '已暂停',len(self.owned),'个图标')
            for name,row in sorted(self.owned.items()):
                print(', '.join(row['apps']), '→', row['file'])
            return
        if action in ('disable','enable'):
            state['enabled'] = action=='enable'
        if action=='sync' and not state.get('enabled',True):
            return
        if not (self.icons/'Colloid/index.theme').is_file() or not self.dest.is_dir() or not any(
                self.dest == self.icons/n/'apps/scalable' for n in THEMES):
            raise ValueError('未找到用户目录内的 Colloid 主题，未做改动')
        config = self.home/'.config/desktop-appearance-manager/profile.toml'
        profile = tomllib.loads(config.read_text()) if config.exists() else {}
        active = profile.get('appearance',{}).get('icons','Colloid') in (*THEMES, 'Colloid-Tabler')
        if not active and not records and not any(r.get('dam') for r in self.owned.values()) and action!='disable':
            print('当前配置未选择 Colloid，跳过')
            return
        ignored = set(profile.get('automation',{}).get('exclude',[]))
        inventory = self.home/'.local/state/desktop-appearance-manager/inventory.json'
        data = json.loads(inventory.read_text()) if inventory.exists() else {}
        if manager:
            data = manager.data
        ignored.update(data.get('skip',[]))
        local = self.home/'.local/share/applications'
        backup = self.state/'originals'
        managed = data.get('owned', {})
        # Only explicitly selected desktop ID / original icon pairs opt in to
        # resizing native artwork. Never replace the shared Colloid source.
        rules = self.home/'.config/unite-app-icons/theme-apps.json'
        selected = json.loads(rules.read_text()) if rules.is_file() else {}
        if not isinstance(selected,dict) or any(
                not isinstance(v,str) or not NAME.fullmatch(v) or v.endswith('-symbolic')
                or v.startswith('unite-app-icons-') for v in selected.values()):
            raise ValueError('无效的 Colloid 应用图标规则')
        apps, fixed, protected = discover(self.roots, ignored, local, records, backup, managed, selected)
        enabled = action!='disable' and active
        if not enabled:
            fixed.clear()
        # The DAM launcher generator already selects the desktop ID as an icon
        # candidate. Use that interface rather than altering its managed files.
        dam_sources = {}
        refresh = set()
        keep = set()
        if manager and managed:
            manager.discover()
            for key in managed.keys() & manager.entries.keys():
                app = manager.entries[key]
                if self.owned.get(key, {}).get('dam'):
                    if app['reason']:
                        keep.add(key)
                        continue
                    refresh.add(key)
                raw = app['fields'].get('Icon','')
                if not raw.startswith('/') or not enabled or key in ignored or app['reason']:
                    continue
                try:
                    current = eligible(launchers.read(manager.target(key)))
                    if current.startswith('/') or (current==key and key in refresh):
                        dam_sources[key] = launchers.icon_path(app['text'].encode())
                        refresh.add(key)
                        apps.pop(key,None)
                except (OSError,ValueError,configparser.Error,KeyError):
                    continue
        for key in fixed:
            if key in records and records[key]['alias'] != fixed[key].alias:
                raise ValueError('启动项别名不一致')
        names = set(apps) | set(dam_sources) | {e.alias for e in fixed.values()}
        native = self.native(names)
        needed = set(apps)-native if enabled else set()
        sources = originals(self.roots, needed) if needed else {}
        for key,entry in fixed.items():
            if entry.alias in native:
                continue
            try:
                icon = launchers.icon_path(entry.data)
                if icon is None and key in selected:
                    name = selected[key]
                    if name in self.owned or launchers.field(entry.data)[1].decode() != name:
                        continue
                    candidate = self.dest/(name+'.svg')
                    if not candidate.resolve().is_relative_to(self.icons):
                        continue
                    icon = candidate
                if icon and icon.suffix.lower() in SUFFIXES and icon.is_file():
                    sources[entry.alias] = icon
                    apps[entry.alias] = [key]
            except (OSError,ValueError) as exc:
                print('跳过',key,exc)
        for key,source in dam_sources.items():
            if key not in native and source and source.suffix.lower() in SUFFIXES and source.is_file():
                sources[key] = source
                apps[key] = [key]
        # Restore launchers before cleaning up icons. An edited override must
        # never be deleted or left pointing at a missing image.
        def restore(key):
            nonlocal launcher_changed
            row = records[key]
            try:
                if key in protected or key in managed:
                    keep.add(row['alias'])
                    return
                print('恢复启动项', key)
                if not self.preview:
                    launchers.undo(key, local/(key+'.desktop'), row, backup)
                    del records[key]
                    launcher_changed = True
            except (OSError, ValueError) as exc:
                keep.add(row['alias'])
                print('保护启动项',key,exc)
        for key,row in list(records.items()):
            if key not in fixed or row['alias'] not in sources:
                restore(key)
        for name in sorted(set(self.owned) | set(sources)):
            try:
                if name in keep:
                    continue
                if name not in sources:
                    self.remove(name)
                    continue
                self.adapt(name,apps[name],sources[name],dam=name in dam_sources)
                if self.preview:
                    continue
                if name in dam_sources and name in self.owned:
                    self.owned[name]['dam'] = True
                key = apps[name][0]
                if key in fixed and fixed[key].alias == name:
                    if name in self.owned:
                        if fixed[key].apply(records,backup):
                            launcher_changed = True
                    elif key in records:
                        restore(key)
            except (OSError,ValueError,subprocess.TimeoutExpired) as exc:
                # A broken replacement image must never pin an outdated system Exec.
                if name in sources:
                    key = apps[name][0]
                    if key in records and not records[key]['personal'] and records[key]['alias']==name:
                        restore(key)
                print('跳过',name,str(exc)[:150],file=sys.stderr)
        if manager and not self.preview:
            for key in refresh:
                try:
                    if launchers.refresh_dam(manager,key):
                        launcher_changed = True
                except (OSError,ValueError) as exc:
                    print('跳过 DAM 启动项',key,exc,file=sys.stderr)
        if self.preview:
            return
        if self.changed:
            state['refresh'] = True
        def save():
            data = json.dumps(state,ensure_ascii=False,indent=2,sort_keys=True).encode()
            if not self.db.is_file() or self.db.read_bytes()!=data:
                atomic(self.db,data)
        save()
        if state.get('refresh'):
            for theme in self.themes:
                subprocess.run(['/usr/bin/gtk-update-icon-cache','-qft',str(theme)],check=True,timeout=30)
            state.pop('refresh')
            save()
            self.changed = True
        if self.changed or launcher_changed:
            refresh_dock(self.home)
        print('托管图标',len(self.owned))


if __name__=='__main__':
    parser=argparse.ArgumentParser(description='统一 Colloid 应用图标尺寸')
    parser.add_argument('action', choices=('check','sync','status','enable','disable'))
    parser.add_argument('--watch', action='store_true', help='由 COSMIC 的自动扫描服务调用')
    opts=parser.parse_args()
    if opts.watch and 'COSMIC' not in os.getenv('XDG_CURRENT_DESKTOP','').upper().split(':'):
        sys.exit(0)
    try:
        Extension(Path.home()).run(opts.action)
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        sys.exit(str(exc))
