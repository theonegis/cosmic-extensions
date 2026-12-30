#!/usr/bin/python3
"""Opt in to on-demand startup of the two stock COSMIC overlays."""
import os
from pathlib import Path
import sys

from install import BIN, HOME, ROOT, put, verify


def configure(action):
    src = (ROOT / 'stock-on-demand').read_bytes()
    targets = [BIN.with_name(name) for name in ('cosmic-app-library', 'cosmic-launcher')]
    for target in targets:
        if target.is_symlink() or (target.exists() and target.read_bytes() != src):
            raise ValueError(f'已有其他程序，保留 {target}')
    if action == 'restore':
        for target in targets:
            if target.exists():
                target.unlink()
        return
    if action == 'install':
        verify()
        if not os.access(HOME / '.local/bin/cosmic-search-light', os.X_OK):
            raise ValueError('请先安装 Search Light')
        for target in targets:
            if not target.exists():
                put(target, src, 0o755)
    for target in targets:
        if not os.access(target, os.X_OK) or target.read_bytes() != src:
            raise ValueError(f'请检查 {target}')
        print('按需启动', target)


if __name__ == '__main__':
    if os.geteuid() == 0 or sys.argv[1:] not in (['install'], ['restore'], ['verify']):
        sys.exit('普通用户运行 ./stock.py install|verify|restore')
    configure(sys.argv[1])
