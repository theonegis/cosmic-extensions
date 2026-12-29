"""User-local maintenance of the patched COSMIC compositor, file manager and panel."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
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
            + ["cosmic-window-state/window-state.patch"],
    "panel": ["cosmic-panel-ime/cosmic-panel-ime.patch"],
    "files-applet": ["quicklook/default-open.patch", "quicklook/desktop.patch"],
    "files": ["quicklook/preview.patch", "quicklook/unified.patch", "quicklook/default-open.patch"],
}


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


def apply_patches(src, patches):
    for patch in patches:
        data = patch.read_bytes()
        if patch.name == "preview.patch":
            deps = tomllib.loads((src / "Cargo.lock").read_text())["package"]
            versions = [d["version"] for d in deps if d["name"] == "zbus"]
            version, = [v for v in versions if v.startswith("6.")]
            name = "zbus " + version if len(versions) > 1 else "zbus"
            data = data.replace(b'"zbus 6.5.0"', json.dumps(name).encode())
        print("应用", patch.name, flush=True)
        subprocess.run(["patch", "--batch", "--forward", "-F0", "-p1"],
                       cwd=src, input=data, check=True)


class Task:
    def __init__(self, kind, *, launch=False):
        self.kind = kind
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
        return [binary, version, {p.name: digest(p) for p in recipe}]

    def valid(self, full=False):
        try:
            data = json.loads(self.ready.read_text())
            return (data["inputs"] == self.inputs() and os.access(self.binary, os.X_OK)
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
        apply_patches(src, self.patches)
        subprocess.run(["bash", ROOT / "compile.sh", self.name], cwd=src, check=True)
        return src / "target/release" / self.name

    def publish(self, candidate, inputs):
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
        record = dict(inputs=inputs, stamp=stamp(self.binary), sha256=checksum)
        atomic(self.ready, json.dumps(record).encode())
        if not self.valid(full=True):
            raise ValueError("发布后校验失败")

    def maintain(self):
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


def main():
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
