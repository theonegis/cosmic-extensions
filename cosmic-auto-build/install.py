"""Install only the isolated visual regression tools."""
from pathlib import Path
import fcntl
import sys

ROOT = Path(__file__).resolve().parent
BASE = Path.home()/'.local/lib/cosmic-auto-build'
sys.path.insert(0,str(ROOT.parent/'cosmic-dam/backend'))
from dam.engine import put


def visual_files():
    # Only distribute the test clients and runner, never local captures or builds.
    yield "visual.py", ROOT/"visual.py"
    for path in (ROOT.parent/"blur-app-shell/tests").iterdir():
        if path.name in ("panels.sh", "stripes.py") and path.is_file() and not path.is_symlink():
            yield "fixtures/"+str(path.relative_to(ROOT.parent)), path


def deploy():
    BASE.mkdir(parents=True, exist_ok=True)
    with (BASE / "build.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        put(BASE / "test-default.sh", (ROOT.parent / "quicklook/test-default.sh").read_bytes())
        # Reuse the existing local Xvfb test tools on systems without Xvfb.
        for name in ("Xvfb", "xvfb-run"):
            tool = ROOT.parent / "blur-app-shell/build/deps/usr/bin" / name
            if not (Path("/usr/bin") / name).exists() and tool.is_file():
                put(BASE / "probe-tools" / name, tool.read_bytes(), 0o755)
        for dest, src in visual_files():
            put(BASE / dest, src.read_bytes())


if __name__ == "__main__":
    deploy()
