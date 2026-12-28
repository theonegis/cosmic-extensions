#!/usr/bin/env python3
"""Update just the installed DAM switcher binary and its restore checksum."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

home = Path.home()
root = Path(__file__).resolve().parent.parent / "cosmic-switcher"
state = home / ".local/state/cosmic-switcher"
name = ".local/bin/cosmic-switcher"
binary = home / name
unit = "cosmic-switcher.service"
manifest = Path(json.loads((state / "active.json").read_text())["backup"]) / "manifest.json"
files = json.loads(manifest.read_text())
source = root / "target/debug/cosmic-switcher"
if len(sys.argv) == 2:
    source = Path(sys.argv[1]).resolve()
elif len(sys.argv) != 1:
    sys.exit("usage: update-switcher.py [binary]")


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def replace(src, dest):
    with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as tmp:
        path = Path(tmp.name)
    try:
        shutil.copy2(src, path)
        os.replace(path, dest)
    finally:
        path.unlink(missing_ok=True)


def verify():
    subprocess.run([sys.executable, "-B", root / "scripts/dam.py", "verify"], check=True)


def restart():
    subprocess.run(["systemctl", "--user", "restart", unit], check=True)
    verify()


if (manifest.is_symlink() or manifest.resolve().parent.parent != state
        or binary.is_symlink() or files.get(name) != digest(binary)
        or not source.is_file() or not os.access(source, os.X_OK)):
    sys.exit("Unexpected installation or missing build. No changes made.")
verify()
new = digest(source)
if new == files[name]:
    sys.exit(0)
backup = Path(tempfile.mkdtemp(dir=state, prefix="before-icons-"))
print("Backup", backup, flush=True)
shutil.copy2(binary, backup / binary.name)
shutil.copy2(manifest, backup / manifest.name)
files[name] = new
updated = backup / "updated.json"
updated.write_text(json.dumps(files, indent=2))
updated.chmod(manifest.stat().st_mode & 0o777)
try:
    replace(source, binary)
    if digest(binary) != new:
        raise RuntimeError("Binary verification failed")
    replace(updated, manifest)
    restart()
except BaseException:
    replace(backup / binary.name, binary)
    replace(backup / manifest.name, manifest)
    restart()
    raise
