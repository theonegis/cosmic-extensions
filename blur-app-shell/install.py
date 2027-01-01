#!/usr/bin/python3
"""Install or remove the per-user launcher without changing /usr/bin."""
import argparse
import hashlib
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
VERSION = "0.1~1798052684~26.04~2b5c481"
SYSTEM = 'exec /usr/bin/cosmic-comp "$@"'
BLOCK = f'''# BEGIN blur-app-shell
if [ ! -e "$HOME/.config/disable-blur-app-shell" ] &&
   [ -x "$HOME/.local/lib/blur-app-shell/cosmic-comp" ] &&
   [ "$(LD_PRELOAD= /usr/bin/dpkg-query -W -f='${{Version}}' cosmic-comp 2>/dev/null)" = "{VERSION}" ]; then
    exec "$HOME/.local/lib/blur-app-shell/cosmic-comp" "$@"
fi
# END blur-app-shell
{SYSTEM}'''
BASE = "#!/bin/sh\n" + SYSTEM + "\n"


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


def manage(home, remove=False):
    if (home/".local/bin/cosmic-native-blur").is_file():
        raise SystemExit("独立磨砂已安装，请使用 install-native.py 更新，保留原版合成器。")
    local = home / ".local"
    launcher = local / "bin/cosmic-comp"
    lib = local / "lib/blur-app-shell"
    gui = local / "bin/blur-app-shell"
    desktop = local / "share/applications/io.github.BlurAppShell.desktop"
    marker = lib / "created-launcher"
    binary = lib / "cosmic-comp"
    if launcher.is_symlink():
        raise SystemExit("启动器是符号链接，已停止以保护原文件。")
    original = launcher.read_text() if launcher.exists() else BASE
    block = BLOCK
    for filename in ("comp.block", "comp.v1.block"):
        auto = ROOT.parent / "cosmic-auto-build" / filename
        if auto.is_file() and auto.read_text() + SYSTEM in original:
            if not remove:
                raise SystemExit("已由 DAM 自动维护，请使用 cosmic-auto-build/install.py 更新。")
            block = auto.read_text() + SYSTEM
            break
    clean = original.replace(block, SYSTEM)
    if "BEGIN blur-app-shell" in clean or clean.splitlines().count(SYSTEM) != 1:
        raise SystemExit("无法识别 cosmic-comp 启动器，已保留原文件。")
    if remove:
        if original != clean:
            if marker.exists() and clean == BASE:
                launcher.unlink()
            else:
                write(launcher, clean.encode())
        if (lib / "installed").exists():
            for path in (binary, gui, desktop, marker, lib / "installed",
                         local / "state/blur-app-shell/settings.sha256"):
                path.unlink(missing_ok=True)
        return
    if not (lib / "installed").exists() and any(p.exists() for p in (gui, desktop, binary)):
        raise SystemExit("安装目标有同名文件，已停止。")
    version = subprocess.check_output(["dpkg-query", "-W", "-f=${Version}", "cosmic-comp"], text=True)
    if version != VERSION:
        raise SystemExit("系统合成器版本已变化，请先移植补丁。")
    src = ROOT / "build/cosmic-comp"
    if not src.is_file():
        raise SystemExit("请先运行 ./build.sh")
    subprocess.run([src, "--version"], check=True)
    program = ui_bytes()
    if not launcher.exists():
        write(marker, b"", 0o600)
    write(lib / "installed", VERSION.encode(), 0o600)
    write(binary, src.read_bytes())
    write(gui, program)
    write(local / "state/blur-app-shell/settings.sha256", digest(program), 0o600)
    entry = f"""[Desktop Entry]
Type=Application
Name=应用背景模糊
Comment=设置应用程序、搜索和切换面板的磨砂效果与不透明度
Exec="{gui}"
Icon=preferences-desktop-theme
Categories=Settings;DesktopSettings;
Keywords=Blur;COSMIC;Glass;模糊;磨砂;
""".encode()
    if not (local / "lib/desktop-appearance-manager/dam-gui").is_file():
        write(desktop, entry, 0o644)
    updated = "\n".join(BLOCK if line == SYSTEM else line for line in clean.split("\n"))
    write(launcher, updated.encode())


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--remove", action="store_true")
    actions.add_argument("--ui-only", action="store_true", help="仅升级已有设置程序，不修改合成器")
    args = parser.parse_args()
    if args.ui_only:
        if os.geteuid() == 0:
            raise SystemExit("请使用普通桌面账户。")
        update_ui(Path.home())
        print("已更新 Rust 设置程序，下次打开窗口生效。")
        raise SystemExit(0)
    manage(Path.home(), args.remove)
    print("已卸载，保留应用规则。" if args.remove else "已安装。")
    print("下次登录 COSMIC 后生效。")
