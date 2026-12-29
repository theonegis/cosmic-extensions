"""Deploy recipes for existing COSMIC customizations."""
from pathlib import Path
import fcntl
import runpy
import subprocess
from maintain import ROOT, LIB, PATCHES, atomic

HOME = Path.home()
BASE = LIB / "cosmic-auto-build"
UNITS = HOME / ".config/systemd/user"


def previous_launcher(script):
    """Only accept the exact pre-stock-mode panel/files launcher on upgrade."""
    return script.replace(b'if [ ! -e "$HOME/.config/cosmic-stock-core" ] &&\n   ', b'if ', 1)


def panel_launcher():
    panel = HOME / ".local/bin/cosmic-panel"
    if panel.is_symlink() or not panel.is_file():
        return {}
    launcher = (ROOT / "panel.launcher").read_bytes()
    standalone = (ROOT.parent / "cosmic-panel-ime/launcher").read_bytes()
    if panel.read_bytes() not in (standalone, launcher, previous_launcher(launcher)):
        print("保留现有的自定义面板启动器，跳过面板安装")
        return {}
    return {panel: launcher}


def launchers():
    blur = runpy.run_path(str(ROOT.parent / "blur-app-shell/install.py"))
    comp = HOME / ".local/bin/cosmic-comp"
    files = HOME / ".local/bin/cosmic-files"
    if comp.is_symlink() or files.is_symlink():
        raise ValueError("请检查启动器符号链接")
    script = comp.read_text()
    block = (ROOT / "comp.block").read_text() + blur["SYSTEM"]
    for old in (blur["BLOCK"], (ROOT / "comp.v1.block").read_text() + blur["SYSTEM"]):
        if script.count(old) == 1:
            script = script.replace(old, block)
    if script.count(block) != 1 or script.count("# BEGIN blur-app-shell") != 1:
        raise ValueError("无法识别 cosmic-comp 启动器")
    launcher = (ROOT / "files.launcher").read_bytes()
    legacy = launcher.replace(b'   [ ! -e "$HOME/.config/disable-cosmic-files-window" ] &&\n', b'')
    if files.read_bytes() not in (launcher, legacy, previous_launcher(legacy),
                                  (ROOT.parent / "quicklook/cosmic-files").read_bytes()):
        raise ValueError("无法识别 cosmic-files 启动器")
    applet = files.with_name("cosmic-files-applet")
    desktop = (ROOT / "files-applet.launcher").read_bytes()
    old_desktop = legacy.replace(b"/cosmic-files", b"/cosmic-files-applet")
    if applet.is_symlink() or (applet.exists() and applet.read_bytes() not in
            (desktop, old_desktop, previous_launcher(old_desktop),
             (ROOT.parent / "quicklook/cosmic-files-applet").read_bytes())):
        raise ValueError("无法识别 cosmic-files-applet 启动器")
    return {comp: script.encode(), files: launcher, applet: desktop, **panel_launcher()}


def visual_files():
    # Only distribute the test clients and runner, never local captures or builds.
    yield "visual.py", ROOT/"visual.py"
    for rel in ("blur-app-shell/test_blur.py", "blur-app-shell/blur_app_shell.py",
                "blur-app-shell/install.py", "cosmic-search-light/tests/scene.py"):
        yield "fixtures/"+rel, ROOT.parent/rel
    for path in (ROOT.parent/"blur-app-shell/tests").iterdir():
        if path.suffix in (".sh", ".py", ".c") and path.is_file() and not path.is_symlink():
            yield "fixtures/"+str(path.relative_to(ROOT.parent)), path


def deploy():
    scripts = launchers()
    kinds = ["comp", "files"]
    if HOME / ".local/bin/cosmic-panel" in scripts:
        kinds.append("panel")
    BASE.mkdir(parents=True, exist_ok=True)
    with (BASE / "build.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        for name in ("maintain.py", "compile.sh"):
            atomic(BASE / name, (ROOT / name).read_bytes())
        atomic(BASE / "test-default.sh", (ROOT.parent / "quicklook/test-default.sh").read_bytes())
        # Reuse the existing local Xvfb test tools on systems without Xvfb.
        for name in ("Xvfb", "xvfb-run"):
            tool = ROOT.parent / "blur-app-shell/build/deps/usr/bin" / name
            if not (Path("/usr/bin") / name).exists() and tool.is_file():
                atomic(BASE / "probe-tools" / name, tool.read_bytes(), 0o755)
        for dest, src in visual_files():
            atomic(BASE / dest, src.read_bytes())
        patches = {"blur-app-shell/panel-blur.patch"}
        for kind in [*kinds, "files-applet"]:
            patches.update(PATCHES[kind])
        for patch in sorted(patches):
            atomic(BASE / Path(patch).name, (ROOT.parent / patch).read_bytes())
        for kind in kinds:
            unit = UNITS / f"cosmic-local-build@{kind}.service.d/auto.conf"
            atomic(unit, (ROOT / "auto.conf").read_bytes())
        for path, data in scripts.items():
            backup = BASE / "previous" / path.name
            if path.exists() and not backup.exists():
                atomic(backup, path.read_bytes(), 0o755)
            atomic(path, data, 0o755)
    return kinds


def enable(kinds):
    ctl = ["systemctl", "--user"]
    subprocess.run(ctl + ["daemon-reload"], check=True)
    names = ["cosmic-local-build@" + k for k in kinds]
    subprocess.run(ctl + ["enable", "--now"] + [n + ext for n in names
                   for ext in (".timer", ".path")], check=True)
    subprocess.run(ctl + ["start", "--no-block"] + [n + ".service" for n in names], check=True)


if __name__ == "__main__":
    enable(deploy())
