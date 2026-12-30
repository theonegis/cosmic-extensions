#!/usr/bin/python3
"""Route the stock overlay commands per user, without replacing package files."""
import os
from pathlib import Path
import sys

from install import BIN, HOME, ROOT, put, verify


def configure(action):
    managed = {mode: (ROOT / ('stock-' + mode)).read_bytes()
               for mode in ('on-demand', 'exclusive')}
    targets = [BIN.with_name(name) for name in ('cosmic-app-library', 'cosmic-launcher')]
    for target in targets:
        if target.is_symlink() or (target.exists() and target.read_bytes() not in managed.values()):
            raise ValueError(f'已有其他程序，保留 {target}')
    if action == 'restore':
        for target in targets:
            if target.exists():
                target.unlink()
        return
    if action == 'verify':
        if not targets[0].is_file():
            raise ValueError('尚未安装')
        src = targets[0].read_bytes()
    else:
        src = managed['exclusive' if action == 'exclusive' else 'on-demand']
        verify()
        if not os.access(HOME / '.local/bin/cosmic-search-light', os.X_OK):
            raise ValueError('请先安装 Search Light')
        for target in targets:
            if not target.exists() or target.read_bytes() != src:
                put(target, src, 0o755)
    for target in targets:
        if not os.access(target, os.X_OK) or target.read_bytes() != src:
            raise ValueError(f'请检查 {target}')
        print('仅用自定义面板' if src == managed['exclusive'] else '按需启动', target)


if __name__ == '__main__':
    if os.geteuid() == 0 or sys.argv[1:] not in (['install'], ['exclusive'], ['restore'], ['verify']):
        sys.exit('普通用户运行 ./stock.py exclusive|install|verify|restore')
    configure(sys.argv[1])
