"""Build and stage the selected GTK 4 overlay for the existing user entry."""
from pathlib import Path
import hashlib
import os
import subprocess

ROOT = Path(__file__).resolve().parent
EXE = 'cosmic-overlays'
LIB = 'libgtk4-layer-shell.so.0'
STAMP = 'native.sha256'


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def verify(folder):
    if (folder / STAMP).is_symlink():
        raise ValueError('安装清单不能是符号链接')
    entries = dict(line.split(' ', 1) for line in (folder / STAMP).read_text().splitlines())
    if set(entries) not in ({EXE}, {EXE, LIB}) or (folder / LIB).exists() != (LIB in entries):
        raise ValueError('浮层组件清单异常')
    for name, digest in entries.items():
        target = folder / name
        if target.is_symlink() or checksum(target.read_bytes()) != digest:
            raise ValueError(f'保留已修改的文件 {target}')
    if not os.access(folder / EXE, os.X_OK):
        raise ValueError('浮层程序缺少执行权限')
    return entries


def apply_changes(changes, validate, put):
    # Keep originals in memory only until validation succeeds. DAM may also
    # have applied a matching shortcut while the profile was being written.
    try:
        for path, (old, new, mode) in changes.items():
            current = path.read_bytes()
            if path.is_symlink() or current not in (old, new):
                raise ValueError(f'配置已变化 {path}')
            if current != new:
                put(path, new, mode)
        validate()
    except Exception:
        for path, (old, new, mode) in changes.items():
            if not path.is_symlink() and path.is_file() and path.read_bytes() == new:
                put(path, old, mode)
        raise


def stage(folder, put):
    if any((folder / name).is_symlink() for name in (EXE, LIB, STAMP)):
        raise ValueError('安装目录包含符号链接')
    if (folder / STAMP).exists():
        verify(folder)
    elif any((folder / name).exists() for name in (EXE, LIB)):
        raise ValueError('保留未受管理的本地文件')
    subprocess.run([ROOT / 'build-local', 'build', '--locked', '--release', '--target-dir', 'target'], check=True)
    files = {EXE: (ROOT / 'target/release' / EXE).read_bytes()}
    bundle = list((ROOT / 'build/deps/usr/lib').glob('*/' + LIB))
    if bundle:
        files[LIB] = bundle[0].read_bytes()
    elif (folder / LIB).exists():
        files[LIB] = (folder / LIB).read_bytes()
    manifest = ''.join(f'{name} {checksum(data)}\n' for name, data in files.items())
    for name, data in files.items():
        put(folder / name, data, 0o755)
    put(folder / STAMP, manifest.encode(), 0o644)
    verify(folder)
    linked = subprocess.check_output(['ldd', folder / EXE], env={**os.environ, 'LC_ALL': 'C'}, text=True)
    if 'not found' in linked or LIB not in linked:
        raise ValueError('GTK 4 浮层依赖缺失，请先运行 cosmic-overlays/prepare-deps')


def remove(folder):
    if (folder / STAMP).is_file():
        for name in verify(folder):
            (folder / name).unlink()
        (folder / STAMP).unlink()


class Service:
    def __init__(self, name, mode, app_id):
        self.unit = name + '.service'
        self.path = Path.home() / '.config/systemd/user' / self.unit
        # An app opened from search may outlive the overlay when it is updated.
        self.data = f"""[Unit]
Description=Resident {name} overlay
After=graphical-session-pre.target
PartOf=graphical-session.target
ConditionEnvironment=WAYLAND_DISPLAY

[Service]
Type=dbus
BusName={app_id}
ExecStart=%h/.local/lib/{name}/cosmic-overlays {mode} --gapplication-service
Restart=on-failure
RestartSec=2
KillMode=process

[Install]
WantedBy=graphical-session.target
""".encode()
        self.wrapper = f'''#!/bin/sh
unset WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_PANEL_NAME COSMIC_TABLER_MANAGED
activate() {{
    set -- Activate 'a{{sv}}' 0
    if [ "{name}" = cosmic-search-light ] && [ "${{COSMIC_SEARCH_LIGHT_BLUR:-}}" = 0 ]; then
        set -- ActivateAction 'sava{{sv}}' plain 0 0
    fi
    /usr/bin/busctl --user --auto-start=no --timeout=5 call {app_id} /{app_id.replace('.', '/')} org.freedesktop.Application "$@"
}}
activate 2>/dev/null && exit 0
# A service can be missing during login or immediately after a crash.
/usr/bin/systemctl --user start {self.unit} 2>/dev/null && activate && exit 0
exec "$HOME/.local/lib/{name}/cosmic-overlays" {mode}
'''.encode()

        # Recognize managed pre-GTK4 entries for an in-place upgrade only.
        self.previous_unit = self.data.replace(
            f'%h/.local/lib/{name}/cosmic-overlays {mode}'.encode(),
            f'/usr/bin/python3 -B -s %h/.local/lib/{name}/{mode}.py'.encode())
        self.previous_wrapper = self.wrapper.replace(
            f'"$HOME/.local/lib/{name}/cosmic-overlays" {mode}'.encode(),
            f'/usr/bin/python3 -B -s "$HOME/.local/lib/{name}/{mode}.py"'.encode())

        self.original_wrapper = self.wrapper
        if mode == "grid":
            self.wrapper = self.wrapper.replace(b'activate() {', b'''if [ "$1" = --unhide ]; then
    exec "$HOME/.local/lib/cosmic-app-grid/cosmic-overlays" grid "$@"
fi
activate() {''')

    def check_target(self, entry, folder, legacy):
        if os.geteuid() == 0:
            raise ValueError('请使用普通桌面用户')
        if (entry.is_symlink() or folder.is_symlink() or
                (entry.exists() and entry.read_bytes() not in (legacy, self.previous_wrapper, self.original_wrapper, self.wrapper))):
            raise ValueError('已有其他安装入口，未覆盖')

    def verify_target(self, entry, folder):
        if entry.is_symlink() or folder.is_symlink() or not os.access(entry, os.X_OK) or entry.read_bytes() != self.wrapper:
            raise ValueError('启动脚本不完整')
        verify(folder)

    def run(self, args, apply, validate, put):
        if args == ['verify']:
            validate()
            self.verify()
            return
        if args not in (['install'], ['update'], ['restore']):
            raise SystemExit('用法 ./install.py install|update|verify|restore')
        self.check()
        restore = args == ['restore']
        apply(restore, update=args == ['update'])
        self.configure(put, restore)

    def check(self):
        if self.path.is_symlink() or (self.path.exists() and self.path.read_bytes() not in (self.data, self.previous_unit)):
            raise ValueError(f'保留已有的自定义服务 {self.path}')

    def systemctl(self, *args):
        subprocess.run(['systemctl', '--user', *args], check=True)

    def verify(self):
        self.check()
        if not self.path.is_file() or self.path.read_bytes() != self.data:
            raise ValueError(f'缺少 {self.path}')
        for action in ('is-enabled', 'is-active'):
            self.systemctl(action, '--quiet', self.unit)

    def configure(self, put, restore):
        self.check()
        if restore:
            if self.path.exists():
                self.systemctl('disable', '--now', self.unit)
                self.path.unlink()
                self.systemctl('daemon-reload')
        else:
            put(self.path, self.data, 0o644)
            self.systemctl('daemon-reload')
            self.systemctl('enable', self.unit)
            self.systemctl('restart', self.unit)
            self.verify()
