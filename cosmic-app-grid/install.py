#!/usr/bin/python3
"""Install the per-user launcher and manage the grid and disabled launcher shortcuts."""
from pathlib import Path
import os
import shutil
import stat
import subprocess
import sys
import tempfile

HOME = Path.home()
ROOT = Path(__file__).resolve().parent
SHARED = ROOT.parent / 'cosmic-search-light'
sys.path.insert(0, str(HOME / '.local/lib/desktop-appearance-manager'))
from dam import shortcuts
from dam.engine import put

BIN = HOME / '.local/bin/cosmic-app-grid'
LIB = HOME / '.local/lib/cosmic-app-grid'
STATE = HOME / '.local/state/cosmic-app-grid'
PROFILE = HOME / shortcuts.PROFILE
CUSTOM = HOME / '.config/cosmic' / shortcuts.ENTRY
BUTTON = HOME / '.local/share/applications/local.Colloid.TopbarAppLibrary.desktop'
SPACE = (frozenset(['Super']), 'space')
LAUNCHER = 'System(Launcher)'
LIGHT = 'Spawn("@HOME@/.local/bin/cosmic-search-light")'
APP = 'System(AppLibrary)'
GRID = 'Spawn("@HOME@/.local/bin/cosmic-app-grid")'
WRAPPER = b'''#!/bin/sh
# The panel button inherits a private Wayland socket. Use the desktop display.
unset WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_PANEL_NAME COSMIC_TABLER_MANAGED
exec /usr/bin/python3 -B -s "$HOME/.local/lib/cosmic-app-grid/grid.py"
'''
SOURCES = [ROOT / 'grid.py', SHARED / 'search.py', SHARED / 'appearance.py', SHARED / 'build/frost.so']


def binding(path, action):
    if path == CUSTOM:
        action = action.replace('@HOME@', str(HOME))
    return f"""
    {{
        (modifiers: [Super]): Disable,
        (modifiers: [Super], key: "slash"): Disable,
        (modifiers: [Super], key: "space"): {action},
    }}"""


def updates(restore):
    result = {}
    for path in (PROFILE, CUSTOM, BUTTON):
        if path == BUTTON and not path.exists():
            continue
        if path.is_symlink() or not path.is_file():
            raise ValueError(f'需要常规文件 {path}')
        old = path.read_bytes()
        text = old.decode()
        if path == BUTTON:
            keys = [line for line in text.splitlines() if line.startswith('Exec=')]
            if keys not in (['Exec=cosmic-app-library'], ['Exec=cosmic-app-grid']):
                raise ValueError('已有其他顶栏应用按钮动作，已保留')
            target = 'Exec=cosmic-app-library' if restore else 'Exec=cosmic-app-grid'
            new = text.replace(keys[0] + '\n', target + '\n', 1)
            if target not in new.splitlines():
                raise ValueError('无法更新当前顶栏按钮格式')
        else:
            current = shortcuts.parse(text)
            wanted = binding(path, APP if restore else GRID)
            # Allow migration from the previous Super grid and Super+Space search.
            allowed = {
                '': (APP, GRID, LAUNCHER),
                'slash': (LAUNCHER,),
                'space': (APP, GRID, LAUNCHER, LIGHT),
            }
            for key, (action, *_) in shortcuts.parse(wanted).items():
                if key not in current or current[key][0] == action:
                    continue
                valid = (shortcuts.parse(binding(path, a))[SPACE][0] for a in allowed[key[1]])
                if current[key][0] not in valid:
                    raise ValueError(f'已保留其他 Super 自定义动作 {path}')
            new = shortcuts.merge(text, wanted)[0]
        if old != new.encode():
            result[path] = old, new.encode(), stat.S_IMODE(path.stat().st_mode)
    return result


def verify(restore=False):
    if updates(restore):
        raise ValueError('请核对 DAM、Super 快捷键或个人顶栏按钮')
    if not restore:
        if BIN.read_bytes() != WRAPPER or not os.access(BIN, os.X_OK):
            raise ValueError('启动脚本不完整')
        for source in SOURCES:
            installed = LIB / source.name
            if not installed.is_file() or (source.exists() and source.read_bytes() != installed.read_bytes()):
                raise ValueError(f'需更新 {installed}')
    print('Super 和 Super+/ 禁用，Super+Space →', APP if restore else 'cosmic-app-grid')
    if BUTTON.exists():
        print('顶栏个人按钮 →', 'cosmic-app-library' if restore else 'cosmic-app-grid')


def apply(restore=False):
    if os.geteuid() == 0:
        raise ValueError('请使用普通桌面用户')
    if BIN.is_symlink() or LIB.is_symlink() or (BIN.exists() and BIN.read_bytes() != WRAPPER):
        raise ValueError('已保留其他安装入口')
    changes = updates(restore)
    if not restore:
        if LIB.exists() and not BIN.exists() and any(LIB.iterdir()):
            raise ValueError('安装目录已被占用')
        subprocess.run([SHARED / 'build-frost'], check=True)
        for src in SOURCES:
            put(LIB / src.name, src.read_bytes(), 0o644)
        put(BIN, WRAPPER, 0o755)
    if changes:
        STATE.mkdir(mode=0o700, parents=True, exist_ok=True)
        backup = Path(tempfile.mkdtemp(prefix='backup-', dir=STATE))
        for path in changes:
            shutil.copy2(path, backup / path.name)
        print('已备份', backup)
    try:
        for path, (old, new, mode) in changes.items():
            if path.read_bytes() not in (old, new):
                raise ValueError(f'配置已变化 {path}')
            put(path, new, mode)
        verify(restore)
    except Exception:
        for path, (old, new, mode) in changes.items():
            if path.read_bytes() == new:
                put(path, old, mode)
        raise


if __name__ == '__main__':
    if sys.argv[1:] == ['verify']:
        verify()
    elif sys.argv[1:] in (['install'], ['restore']):
        apply(sys.argv[1:] == ['restore'])
    else:
        sys.exit('用法 ./install.py install|verify|restore')
