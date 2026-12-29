#!/usr/bin/python3
"""Install or remove the per-user launcher without changing /usr/bin."""
import argparse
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


def manage(home, remove=False):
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
            for path in (binary, gui, desktop, marker, lib / "installed"):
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
    if not launcher.exists():
        write(marker, b"", 0o600)
    write(lib / "installed", VERSION.encode(), 0o600)
    write(binary, src.read_bytes())
    write(gui, (ROOT / "blur_app_shell.py").read_bytes())
    write(desktop, f"""[Desktop Entry]
Type=Application
Name=应用背景模糊
Comment=为 COSMIC 窗口分别设置磨砂效果与不透明度
Exec="{gui}"
Icon=preferences-desktop-theme
Categories=Settings;DesktopSettings;
Keywords=Blur;COSMIC;Glass;模糊;磨砂;
""".encode(), 0o644)
    updated = "\n".join(BLOCK if line == SYSTEM else line for line in clean.split("\n"))
    write(launcher, updated.encode())


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--remove", action="store_true")
    args = parser.parse_args()
    manage(Path.home(), args.remove)
    print("已卸载，保留应用规则。" if args.remove else "已安装。")
    print("下次登录 COSMIC 后生效。")
