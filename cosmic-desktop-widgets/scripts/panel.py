"""Manage only the indicator following the two existing left panel buttons."""
from pathlib import Path
import argparse
import re
import tempfile

APP = "local.cosmic.WorkspaceDots"
ENTRY = f'"{APP}"'


def change(text, remove=False):
    match = re.fullmatch(r'(\s*Some\s*\(\s*\(\s*\[)([^\]]*)(\]\s*,\s*\[.*)', text, re.S)
    if not match:
        raise ValueError('无法识别顶栏配置，保留原文件')
    prefix, left, suffix = match.groups()
    if ENTRY in suffix or left.count(ENTRY) > 1:
        raise ValueError('指示器已在其他位置，保留原文件')
    if remove:
        if ENTRY not in left:
            return text
        if left.lstrip().startswith(ENTRY):
            left = re.sub(re.escape(ENTRY) + r'\s*,?', '', left, count=1)
        else:
            left = re.sub(r',\s*' + re.escape(ENTRY), '', left, count=1)
        return prefix + left + suffix
    if ENTRY in left:
        return text
    items = list(re.finditer(r'"[^"]+"', left))
    if len(items) < 2:
        raise ValueError('顶栏左侧少于两个图标，保留原文件')
    before = left[:items[1].end()]
    after = left[items[1].end():]
    sep = left[items[0].end():items[1].start()]
    if not re.fullmatch(r'\s*,\s*', sep):
        raise ValueError('无法确定图标间隔，保留原文件')
    return prefix + before + sep + ENTRY + after + suffix


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--remove', action='store_true')
    args = parser.parse_args()
    home = Path.home()
    panel = home / '.config/cosmic/com.system76.CosmicPanel.Panel/v1'
    path = panel / 'plugins_wings'
    if path.is_symlink():
        raise ValueError('不覆盖符号链接')
    old = path.read_text()
    if not args.remove:
        if ENTRY in (panel / 'plugins_center').read_text():
            raise ValueError('指示器已在顶栏中间')
        for file in ['.local/bin/cosmic-workspace-dots', f'.local/share/applications/{APP}.desktop']:
            if not (home / file).is_file():
                raise ValueError('请先安装工作区指示器')
    new = change(old, args.remove)
    if old == new:
        return
    dest = home / '.local/state/cosmic-desktop-widgets'
    dest.mkdir(parents=True, exist_ok=True)
    backup = dest / 'panel-previous' / path.name
    backup.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest) as stage:
        previous = Path(stage) / path.name
        previous.write_text(old)
        previous.chmod(0o600)
        previous.replace(backup)
    print('原顶栏备份', backup)
    with tempfile.TemporaryDirectory(dir=panel) as stage:
        tmp = Path(stage) / path.name
        tmp.write_text(new)
        tmp.chmod(path.stat().st_mode & 0o777)
        if path.read_text() != old:
            raise ValueError('顶栏配置已变化，停止更新')
        tmp.replace(path)


if __name__ == '__main__':
    main()
