#!/usr/bin/python3
"""Install Search Light in this user's existing DAM setup."""
from pathlib import Path
import os
import stat
import sys

HOME = Path.home()
ROOT = Path(__file__).resolve().parent
DAM = HOME / '.local/lib/desktop-appearance-manager'
sys.path.insert(0, str(DAM))
from dam import shortcuts
from dam.engine import put

PROFILE = HOME / shortcuts.PROFILE
CUSTOM = HOME / '.config/cosmic' / shortcuts.ENTRY
LIB = HOME / '.local/lib/cosmic-search-light'
BIN = HOME / '.local/bin/cosmic-search-light'
KEY = (frozenset(['Alt']), 'space')
STOCK = 'System(Launcher)'
SPAWN = 'Spawn("@HOME@/.local/bin/cosmic-search-light")'
LEGACY = b'''#!/bin/sh
exec /usr/bin/python3 -B -s "$HOME/.local/lib/cosmic-search-light/light.py"
'''
sys.path.insert(0, str(ROOT.parent / 'cosmic-overlays'))
import deploy
SERVICE = deploy.Service('cosmic-search-light', 'light', 'io.github.theonegis.CosmicSearchLight')


def policy(path, action):
    if path == CUSTOM:
        action = action.replace('@HOME@', str(HOME))
    return '{ (modifiers: [Alt], key: "space"): ' + action + ', }'


def tokens(path, action):
    return shortcuts.parse(policy(path, action))[KEY][0]


def inspect(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'需要常规文件 {path}')
    text = path.read_text()
    parsed = shortcuts.parse(text)
    if KEY in parsed and parsed[KEY][0] not in (tokens(path, STOCK), tokens(path, SPAWN)):
        raise ValueError(f'发现其他 Alt+Space 绑定，已保留 {path}')
    return text, parsed[KEY][0] if KEY in parsed else None


def verify(action=SPAWN):
    for path in (PROFILE, CUSTOM):
        if inspect(path)[1] != tokens(path, action):
            raise ValueError(f'绑定没有生效 {path}')
    if action == SPAWN:
        SERVICE.verify_target(BIN, LIB)
    print('Alt+Space →', action)


def apply(restore=False, update=False):
    SERVICE.check_target(BIN, LIB, LEGACY)
    profile, custom = inspect(PROFILE), inspect(CUSTOM)
    action = STOCK if restore else SPAWN
    changes = {}
    for path, (text, key) in ((PROFILE, profile), (CUSTOM, custom)):
        if key != tokens(path, action):
            new = shortcuts.merge(text, policy(path, action))[0]
            changes[path] = text.encode(), new.encode(), stat.S_IMODE(path.stat().st_mode)
    if update and changes:
        raise ValueError("更新模式保留现有快捷键，请核对个人映射")
    if not restore:
        if LIB.exists() and not BIN.exists() and any(LIB.iterdir()):
            raise ValueError('目标目录已有其他文件')
        deploy.stage(LIB, put)
        put(BIN, SERVICE.wrapper, 0o755)
    deploy.apply_changes(changes, lambda: verify(action), put)
    if restore and BIN.exists():
        deploy.remove(LIB)
        BIN.unlink()
        if LIB.is_dir() and not any(LIB.iterdir()):
            LIB.rmdir()


if __name__ == '__main__':
    SERVICE.run(sys.argv[1:] or ['install'], apply, verify, put)
