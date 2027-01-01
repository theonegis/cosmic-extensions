#!/usr/bin/python3
"""Update only the standalone blur configuration UI."""
import argparse
import hashlib
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
def write(path, data, mode=0o755):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        try:
            f.write(data)
            f.close()
            os.chmod(f.name, mode)
            os.replace(f.name, path)
        finally:
            Path(f.name).unlink(missing_ok=True)


UI_BINARY = ROOT / "build/ui-target/release/blur-app-shell"


def ui_bytes():
    if not UI_BINARY.is_file():
        raise SystemExit("请先运行 ./build-settings.sh")
    result = subprocess.run([UI_BINARY, "--list"], check=True, stdout=subprocess.PIPE)
    if not {line.partition(b"\t")[0] for line in result.stdout.splitlines()} >= {
            b"layer:cosmic-app-grid", b"layer:cosmic-search-light", b"layer:cosmic-switcher"}:
        raise SystemExit("设置程序自检失败，保留原版本。")
    return UI_BINARY.read_bytes()


def digest(data):
    return hashlib.sha256(data).hexdigest().encode()


def update_ui(home):
    # A DAM installation owns the compositor and may have a customized .desktop.
    # Only replace the UI executable. Recognize the original and our own upgrades.
    gui = home / ".local/bin/blur-app-shell"
    state = home / ".local/state/blur-app-shell"
    stamp = state / "settings.sha256"
    if any(p.is_symlink() for p in (state, gui, stamp)) or not gui.is_file():
        raise SystemExit("未找到可安全替换的用户设置程序。")
    old = gui.read_bytes()
    # Accept the exact pre-migration release without shipping a second UI.
    previous = b"d5d64da71a797f2bfff30329c1820f7c9922dff8ce0dcc11db3c82e630824cc9"
    signature = stamp.read_bytes() if stamp.exists() else None
    if digest(old) not in (previous, signature):
        raise SystemExit("设置程序有其他修改，已保留。")
    target = ui_bytes()
    if old == target:
        return
    if gui.read_bytes() != old:
        raise SystemExit("设置程序正在更新，已停止。")
    write(gui, target)
    try:
        write(stamp, digest(target), 0o600)
    except OSError:
        write(gui, old)
        raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--ui-only", required=True, action="store_true", help="升级已有设置程序")
    parser.parse_args()
    if os.geteuid() == 0:
        raise SystemExit("请使用普通桌面账户。")
    update_ui(Path.home())
    print("已更新 Rust 设置程序，下次打开窗口生效。")
