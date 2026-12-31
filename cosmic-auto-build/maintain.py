"""User-local maintenance of the patched COSMIC compositor, file manager and panel."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent
LIB = Path.home() / ".local/lib"
DEST = {"comp": "blur-app-shell", "files": "cosmic-quicklook", "files-applet": "cosmic-quicklook", "panel": "cosmic-panel-ime"}
PATCHES = {
    "comp": ["blur-app-shell/" + name + ".patch" for name in
             ("cosmic-comp", "title-font", "wechat-dialog", "client-frames")]
            + ["cosmic-window-state/window-state.patch", "cosmic-window-state/snap-size.patch",
               "cosmic-privacy/privacy-events.patch", "blur-app-shell/workspace-cube.patch"],
    "panel": ["cosmic-panel-ime/cosmic-panel-ime.patch", "cosmic-panel-ime/popup-frame.patch"],
    "files-applet": ["quicklook/default-open.patch", "quicklook/rename-dialog.patch", "quicklook/desktop.patch"],
    "files": ["quicklook/preview.patch", "quicklook/unified.patch", "quicklook/default-open.patch"],
}


# The target lists above select the binary. Each rule has its own source
# precondition (the complete old side of that patch) and independent decision.
RULES = {
    "cosmic-comp": ("功能定制", "按应用磨砂"),
    "title-font": ("Bug 修复", "标题字体跟随主题"),
    "wechat-dialog": ("兼容处理", "微信独立选择窗口"),
    "client-frames": ("功能定制", "窗口圆角、阴影和自绘边框"),
    "window-state": ("功能定制", "记忆普通主窗口"),
    "snap-size": ("兼容处理", "退出最大化时分屏尺寸未生效，仅重试一次"),
    "privacy-events": ("功能定制", "向隐私指示器报告画面捕获和模拟输入"),
    "workspace-cube": ("功能定制", "横向工作区立体切换"),
    "panel-blur": ("功能定制", "浮层独立强度，仅显式开启时生效"),
    "cosmic-panel-ime": ("Bug 修复", "面板转发文字输入"),
    "popup-frame": ("Bug 修复", "弹窗首帧等待内容"),
    "default-open": ("Bug 修复", "使用默认应用"),
    "rename-dialog": ("本地兼容", "桌面重命名焦点和窗口记忆隔离"),
    "desktop": ("功能定制", "图标布局、组件菜单和快捷键"),
    "preview": ("功能定制", "Peek 预览"),
    "unified": ("本地兼容", "统一预览快捷键和图库入口"),
}


def probe_open(kind, binary, *, stock):
    """Only an explicit PASS in a private display proves native behavior."""
    cmd = ["bash", ROOT / "test-default.sh"]
    if kind == "files-applet":
        cmd.append("--desktop")
    env = dict(PATH=f"/usr/bin:/bin:{ROOT}/probe-tools", LC_ALL="C.UTF-8",
               TEST_PROBE="1", TEST_FILES=str(binary))
    if stock:
        env["TEST_STOCK"] = "1"
    with subprocess.Popen(cmd, env=env, start_new_session=True,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as proc:
        try:
            output, _ = proc.communicate(timeout=65)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
            return "unknown"
    if proc.returncode == 0 and b"PASS:" in output:
        return "pass"
    return "fail" if proc.returncode == 10 else "unknown"


def custom_layers():
    """Compile independent layer strength only for users with an override."""
    try:
        rules = json.loads((Path.home() / ".config/blur-app-shell/rules.json").read_bytes())
        return isinstance(rules, dict) and any(
            isinstance(rules.get(key), dict) and rules[key].get("enabled") is True
            for key in ("layer:cosmic-search-light", "layer:cosmic-switcher"))
    except (OSError, ValueError):
        return False


def atomic(path, data, mode=0o600):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            f.write(data)
            f.close()
            tmp.chmod(mode)
            tmp.replace(path)
        finally:
            tmp.unlink(missing_ok=True)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def stamp(path):
    st = path.stat()
    return [st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns]


def decide(src, data, name):
    # Force the requested direction, including for new files. Never let patch
    # guess a reversal, accept context fuzz or write a partial .rej as a test.
    def matches(reverse):
        args = ["patch", "--dry-run", "--force", "-F0", "-p1"]
        if reverse:
            args.append("-R")
        result = subprocess.run(args, cwd=src, input=data, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT)
        if result.returncode not in (0, 1):
            raise ValueError(f"{name} 无法检查: {result.stdout.decode(errors='replace')}")
        return result.returncode == 0

    old, new = matches(False), matches(True)
    if old == new:
        raise ValueError(f"{name} 上下文不明确或只合入部分改动，需复核")
    return "apply" if old else "upstream"


def apply_patches(src, patches, native_open=False):
    decisions = {}
    for patch in patches:
        data = patch.read_bytes()
        if patch.name == "preview.patch":
            deps = tomllib.loads((src / "Cargo.lock").read_text())["package"]
            versions = [d["version"] for d in deps if d["name"] == "zbus"]
            version, = [v for v in versions if v.startswith("6.")]
            name = "zbus " + version if len(versions) > 1 else "zbus"
            data = data.replace(b'"zbus 6.5.0"', json.dumps(name).encode())
        if patch.name == "default-open.patch" and native_open:
            decision = "tested"
        else:
            decision = decide(src, data, patch.name)
        decisions[patch.name] = decision
        print(patch.name, decision, flush=True)
        if decision != "apply":
            continue
        subprocess.run(["patch", "--batch", "--forward", "-F0", "-p1"],
                       cwd=src, input=data, check=True)
    return decisions


class Task:
    def __init__(self, kind, *, launch=False):
        self.kind = kind
        self.decisions = {}
        self.name = "cosmic-" + kind
        self.binary = LIB / DEST[kind] / self.name
        self.package = "cosmic-files" if kind == "files-applet" else self.name
        self.ready = ROOT / (kind + ".json")
        self.patches = [ROOT / Path(p).name for p in PATCHES[kind]]
        if kind == "comp":
            # A settings edit should not invalidate a running build before
            # maintenance has had a chance to switch recipes.
            if launch:
                try:
                    layers = "panel-blur.patch" in json.loads(self.ready.read_bytes())["inputs"][2]
                except (OSError, ValueError, KeyError, TypeError, IndexError):
                    layers = False
            else:
                layers = custom_layers()
            if layers:
                self.patches.append(ROOT / "panel-blur.patch")

    def inputs(self):
        state, binary, source, version = subprocess.check_output([
            "/usr/bin/dpkg-query", "-W",
            "-f=${db:Status-Status} ${Version} ${source:Package} ${source:Version}",
            self.package], text=True).split()
        if state != "installed" or source != self.package:
            raise ValueError("系统包未配置完成或源码包已变化")
        recipe = [ROOT / "maintain.py", ROOT / "compile.sh", *self.patches]
        if self.package == "cosmic-files":
            recipe.append(ROOT / "test-default.sh")
        return [binary, version, {p.name: digest(p) for p in recipe}]

    def valid(self, full=False):
        try:
            data = json.loads(self.ready.read_text())
            return (isinstance(data, dict) and not data.get("native")
                    and data["inputs"] == self.inputs() and os.access(self.binary, os.X_OK)
                    and data["stamp"] == stamp(self.binary)
                    and (not full or data["sha256"] == digest(self.binary)))
        except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError):
            return False

    def verify(self, path):
        libs = subprocess.check_output(["ldd", "-r", path], text=True, stderr=subprocess.STDOUT)
        if "not found" in libs or "undefined symbol" in libs:
            raise ValueError(libs)
        if self.kind == "comp":
            subprocess.run([path, "--version"], check=True, timeout=10)
        elif self.kind == "panel":
            # Panel has no version mode. Never connect a verification process to the desktop.
            subprocess.run(["grep", "-aFq", "zwp_text_input_manager_v3", path], check=True)
        elif self.kind == "files-applet":
            subprocess.run(["grep", "-aFq", "cosmic-desktop-widgets", path], check=True)
        elif path.name == self.name:
            subprocess.run(["grep", "-aFq", "org.gnome.NautilusPreviewer2", path], check=True)

    def build(self, work, version):
        subprocess.run(["apt-get", "-o", "Acquire::Retries=2", "-o", "Acquire::http::Timeout=45",
                        "source", "--only-source", "--download-only", self.package + "=" + version],
                       cwd=work, check=True)
        archive, = work.glob(self.package + "_*.tar.xz")
        src = work / "src"
        src.mkdir()
        subprocess.run(["tar", "xf", archive, "--strip-components=1"], cwd=src, check=True)
        for field, expected in (("Version", version), ("Source", self.package)):
            if subprocess.check_output(["dpkg-parsechangelog", "-S", field],
                                       cwd=src, text=True).strip() != expected:
                raise ValueError("源码包不匹配")
        result = "unknown"
        native_open = False
        if self.package == "cosmic-files":
            result = probe_open(self.kind, Path("/usr/bin") / self.name, stock=True)
            print(self.name, "原版打开方式对照", result, flush=True)
            native_open = result == "pass"
        self.decisions = apply_patches(src, self.patches, native_open)
        if self.decisions.get("default-open.patch") == "upstream" and result == "fail":
            raise ValueError("原版行为与源码对照不一致，需要复核")
        if "apply" not in self.decisions.values():
            # Never install a duplicate build when the package covers every rule.
            return None
        subprocess.run(["bash", ROOT / "compile.sh", self.name], cwd=src, check=True)
        candidate = src / "target/release" / self.name
        if result in ("pass", "fail") and probe_open(self.kind, candidate, stock=False) != "pass":
            raise ValueError("候选程序的默认应用对照测试未通过")
        return candidate

    def native(self):
        try:
            data = json.loads(self.ready.read_bytes())
            return (data["native"] is True and data["inputs"] == self.inputs()
                    and data["stamp"] == stamp(Path("/usr/bin") / self.name))
        except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError):
            return False

    def publish(self, candidate, inputs):
        if candidate is None:
            if (self.inputs() != inputs or set(self.decisions) != {p.name for p in self.patches}
                    or not set(self.decisions.values()) <= {"upstream", "tested"}):
                raise ValueError("原版接管条件已变化")
            record = dict(inputs=inputs, native=True, patches=self.decisions,
                          stamp=stamp(Path("/usr/bin") / self.name))
            atomic(self.ready, json.dumps(record).encode())
            return
        self.verify(candidate)
        checksum = digest(candidate)
        if self.inputs() != inputs:
            raise ValueError("构建期间系统包或补丁已变更")
        if candidate != self.binary:
            atomic(self.binary, candidate.read_bytes(), 0o755)
        if self.kind == "comp":
            atomic(self.binary.parent / "installed", inputs[0].encode())
        elif self.kind == "panel":
            atomic(self.binary.parent / "version", (inputs[0] + "\n").encode())
        record = dict(inputs=inputs, stamp=stamp(self.binary), sha256=checksum, patches=self.decisions)
        atomic(self.ready, json.dumps(record).encode())
        if not self.valid(full=True):
            raise ValueError("发布后校验失败")

    def maintain(self):
        if self.native():
            print(self.name, "原版已满足所有规则，无需重建")
            return
        if self.valid(full=True):
            self.verify(self.binary)
            print(self.name, "已校验，无需重建")
            return
        self.ready.unlink(missing_ok=True)
        inputs = self.inputs()
        print(self.name, "重建", inputs[:2], flush=True)
        cache = Path.home() / ".cache/cosmic-auto-build"
        cache.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cache) as work:
            self.publish(self.build(Path(work), inputs[1]), inputs)
        print(self.name, "安装完成，下次启动生效")


def status():
    labels = {"apply": "应用", "upstream": "暂停（源码已包含）", "tested": "暂停（原版测试通过）"}
    for kind in PATCHES:
        task = Task(kind, launch=True)
        if not task.native() and not task.valid(full=True):
            print(task.name, "未就绪，启动时使用系统版")
            continue
        record = json.loads(task.ready.read_bytes())
        flags = {"comp": ["disable-blur-app-shell"], "panel": ["disable-cosmic-panel-ime"],
                 "files": ["disable-cosmic-quicklook", "disable-cosmic-files-window"],
                 "files-applet": ["disable-cosmic-quicklook", "disable-cosmic-desktop-icons"]}
        opted_out = any((Path.home()/".config"/name).exists()
                        for name in ["cosmic-stock-core", *flags[kind]])
        print(task.name, record["inputs"][0], "启动时使用系统版" if opted_out or record.get("native")
              else "定制版已就绪")
        for path in task.patches:
            category, purpose = RULES[path.stem]
            decision = record.get("patches", {}).get(path.name)
            label = labels.get(decision, "未记录")
            if opted_out and decision == "apply":
                label = "已构建，开关停用"
            print(" ", path.name, category, purpose, label)
        if kind == "comp" and not any(p.stem == "panel-blur" for p in task.patches):
            print("  panel-blur.patch 功能定制 暂停（沿用主题）")


def main():
    if sys.argv[1:] == ["--status"]:
        status()
        return 0
    kind = sys.argv[1]
    if sys.argv[2:] == ["--valid"]:
        return 0 if Task(kind, launch=True).valid() else 1
    if sys.argv[2:]:
        return 2
    os.environ.update(PATH=str(Path.home() / ".cargo/bin") + ":/usr/bin:/bin", LC_ALL="C.UTF-8")
    # Reuse the files unit, but give each binary independent inputs and recovery.
    kinds = ("files-applet", "files") if kind == "files" else (kind,)
    result = 0
    with (ROOT / "build.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        for key in kinds:
            task = Task(key)
            try:
                task.maintain()
            except Exception as exc:
                task.ready.unlink(missing_ok=True)
                print(task.name, "维护失败，下次启动使用系统原版", exc, file=sys.stderr)
                result = 1
    return result


if __name__ == "__main__":
    sys.exit(main())
