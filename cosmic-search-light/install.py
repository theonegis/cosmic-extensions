#!/usr/bin/python3
"""Install Search Light in this user's existing DAM setup."""
from pathlib import Path
import os
import shutil
import stat
import subprocess
import sys
import tempfile

HOME = Path.home()
ROOT = Path(__file__).resolve().parent
DAM = HOME / '.local/lib/desktop-appearance-manager'
sys.path.insert(0, str(DAM))
from dam import shortcuts
from dam.engine import put

PROFILE = HOME / shortcuts.PROFILE
CUSTOM = HOME / '.config/cosmic' / shortcuts.ENTRY
DEFAULTS = Path('/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1/defaults')
LIB = HOME / '.local/lib/cosmic-search-light'
BIN = HOME / '.local/bin/cosmic-search-light'
STATE = HOME / '.local/state/cosmic-search-light'
KEY = (frozenset(['Super']), 'space')
SUPER = (KEY[0], '')
STOCK = 'System(Launcher)'
SPAWN = 'Spawn("@HOME@/.local/bin/cosmic-search-light")'
WRAPPER = b'''#!/bin/sh
exec /usr/bin/python3 -B -s "$HOME/.local/lib/cosmic-search-light/light.py"
'''
SOURCES = ('light.py', 'appearance.py', 'search.py', 'frequent.py')
BRIDGE = ROOT / 'build/frost.so'


def policy(path, action):
    if path == CUSTOM:
        action = action.replace('@HOME@', str(HOME))
    return '{ (modifiers: [Super], key: "space"): ' + action + ', }'


def tokens(path, action):
    return shortcuts.parse(policy(path, action))[KEY][0]


def inspect(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'需要常规文件 {path}')
    text = path.read_text()
    parsed = shortcuts.parse(text)
    if KEY not in parsed or parsed[KEY][0] not in (tokens(path, STOCK), tokens(path, SPAWN)):
        raise ValueError(f'发现其他 Super+Space 绑定，已保留 {path}')
    if SUPER in parsed and parsed[SUPER][0] != tokens(path, STOCK):
        raise ValueError(f'单按 Super 已自定义，已保留 {path}')
    return text, parsed[KEY][0]


def bind(path, action):
    text, _ = inspect(path)
    updated = shortcuts.merge(text, policy(path, action))[0]
    if path.read_text() != text:
        raise ValueError(f'快捷键正在被其他程序修改 {path}')
    put(path, updated.encode(), stat.S_IMODE(path.stat().st_mode))


def verify(action=SPAWN):
    if shortcuts.parse(DEFAULTS.read_text())[SUPER][0] != tokens(CUSTOM, STOCK):
        raise ValueError('单按 Super 的系统默认动作已变化')
    for path in (PROFILE, CUSTOM):
        if inspect(path)[1] != tokens(path, action):
            raise ValueError(f'绑定没有生效 {path}')
    if action == SPAWN:
        if not os.access(BIN, os.X_OK) or BIN.read_bytes() != WRAPPER:
            raise ValueError('启动入口与预期不符')
        if not (LIB / 'frost.so').is_file() or (BRIDGE.is_file() and
                BRIDGE.read_bytes() != (LIB / 'frost.so').read_bytes()):
            raise ValueError('需要更新 Wayland 模糊组件')
        for name in SOURCES:
            if (ROOT / name).read_bytes() != (LIB / name).read_bytes():
                raise ValueError(f'需要更新 {name}')
    print('Super → COSMIC Launcher   Super+Space →', action)


def apply(restore=False):
    if os.geteuid() == 0:
        raise ValueError('请用当前桌面用户安装')
    if BIN.is_symlink() or LIB.is_symlink() or (BIN.exists() and BIN.read_bytes() != WRAPPER):
        raise ValueError('已有其他安装入口，未覆盖')
    if shortcuts.parse(DEFAULTS.read_text())[SUPER][0] != tokens(CUSTOM, STOCK):
        raise ValueError('单按 Super 的默认动作不是 Launcher')
    profile, custom = inspect(PROFILE), inspect(CUSTOM)
    previous = STOCK if profile[1] == tokens(PROFILE, STOCK) else SPAWN
    if custom[1] != tokens(CUSTOM, previous):
        raise ValueError('DAM 与桌面绑定不一致，请先检查')
    action = STOCK if restore else SPAWN
    if previous != action:
        STATE.mkdir(parents=True, exist_ok=True, mode=0o700)
        backup = Path(tempfile.mkdtemp(prefix='backup-', dir=STATE))
        for path in (PROFILE, CUSTOM):
            shutil.copy2(path, backup / path.name)
        print('备份', backup)
    if not restore:
        if LIB.exists() and not BIN.exists() and any(LIB.iterdir()):
            raise ValueError('目标目录已有其他文件')
        subprocess.run([ROOT / 'build-frost'], check=True)
        put(LIB / 'frost.so', BRIDGE.read_bytes(), 0o755)
        for name in SOURCES:
            put(LIB / name, (ROOT / name).read_bytes(), 0o644)
        put(BIN, WRAPPER, 0o755)
    try:
        # The DAM watcher may already have applied the second edit.
        bind(PROFILE, action)
        bind(CUSTOM, action)
        verify(action)
    except Exception:
        if previous != action:
            bind(PROFILE, previous)
            bind(CUSTOM, previous)
        raise
    if restore and BIN.exists():
        BIN.unlink()
        bridge = LIB / 'frost.so'
        if bridge.is_file() and BRIDGE.is_file() and bridge.read_bytes() == BRIDGE.read_bytes():
            bridge.unlink()
        for name in SOURCES:
            file = LIB / name
            if file.is_file() and file.read_bytes() == (ROOT / name).read_bytes():
                file.unlink()
        if LIB.is_dir() and not any(LIB.iterdir()):
            LIB.rmdir()


if __name__ == '__main__':
    if sys.argv[1:] == ['verify']:
        verify()
    elif sys.argv[1:] in ([], ['install'], ['restore']):
        apply(sys.argv[1:] == ['restore'])
    else:
        sys.exit('用法 ./install.py [install|verify|restore]')
