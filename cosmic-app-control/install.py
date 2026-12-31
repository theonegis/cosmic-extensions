#!/usr/bin/env python3
"""Install a per-user COSMIC applet, preserving other panel entries."""
import argparse
import os
from pathlib import Path
import re
import subprocess
from tempfile import NamedTemporaryFile

APP = 'local.cosmic.AppControl'
BIN = 'cosmic-app-control'
ROOT = Path(__file__).resolve().parent


def layout(text, remove=False):
    header = re.match(r'\s*Some\s*\(\s*\(\s*\[', text)
    if not header or not re.search(r'\]\s*,\s*\[.*\]\s*,?\s*\)\s*\)\s*$', text, re.S):
        raise ValueError('未识别顶栏布局，已保留原配置')
    prefix, rest = text[:header.end()], text[header.end():]
    item = f'"{APP}"'
    if item in rest:
        first = re.match(r'\s*' + re.escape(item) + r'\s*,?', rest)
        if not first or rest.count(item) != 1:
            raise ValueError('组件已在其他位置，请在顶栏设置中管理')
        return prefix + rest[first.end():] if remove else text
    return text if remove else prefix + '\n    ' + item + ',' + rest


def publish(path, data, mode):
    path.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=path.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            f.write(data)
            f.flush()
            tmp.chmod(mode)
            tmp.replace(path)
        finally:
            tmp.unlink(missing_ok=True)


def main():
    args = argparse.ArgumentParser()
    args.add_argument('--remove', action='store_true')
    remove = args.parse_args().remove
    os.chdir(ROOT)
    home = Path.home()
    config = Path(os.environ.get('XDG_CONFIG_HOME') or home / '.config')
    data = Path(os.environ.get('XDG_DATA_HOME') or home / '.local/share')
    wings = config / 'cosmic/com.system76.CosmicPanel.Panel/v1/plugins_wings'
    binary = home / '.local/bin' / BIN
    desktop = data / 'applications' / (APP + '.desktop')
    if any(p.is_symlink() for p in (wings, binary, desktop)):
        raise SystemExit('目标是符号链接，已停止安装')
    before = wings.read_bytes()
    after = layout(before.decode(), remove).encode()
    if not remove:
        for step in ['test', 'build']:
            subprocess.run(['cargo', step, '--locked', '--release', '-j4'], check=True)
        target = Path(os.getenv('CARGO_TARGET_DIR', 'target')) / 'release' / BIN
        template = (ROOT / 'data' / desktop.name).read_text()
        entry = template.replace('Exec=' + BIN, f'Exec="{binary}"')
        publish(binary, target.read_bytes(), 0o755)
        publish(desktop, entry.encode(), 0o644)
    if before != after:
        if wings.read_bytes() != before:
            raise SystemExit('顶栏配置已变化，请重试')
        publish(wings, after, wings.stat().st_mode & 0o777)
    if remove:
        desktop.unlink(missing_ok=True)
        binary.unlink(missing_ok=True)


if __name__ == '__main__':
    main()
