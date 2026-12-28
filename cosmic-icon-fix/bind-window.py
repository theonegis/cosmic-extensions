#!/usr/bin/env python3
"""Bind a window ID to an existing user launcher, preserving its other bytes."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def bind(app, window):
    home = Path.home()
    data = Path(os.environ.get("XDG_DATA_HOME", home / ".local/share"))
    state = Path(os.environ.get("XDG_STATE_HOME", home / ".local/state"))
    path = data / "applications" / (app + ".desktop")
    if path.is_symlink() or not path.is_file():
        raise SystemExit(f"Expected a regular user launcher: {path}")
    original = path.read_bytes()
    lines = original.splitlines(keepends=True)
    start = next(i for i, line in enumerate(lines) if line.strip() == b"[Desktop Entry]")
    end = next((i for i in range(start + 1, len(lines))
                if lines[i].lstrip().startswith(b"[")), len(lines))
    key = b"StartupWMClass=" + window.encode()
    for line in lines[start + 1:end]:
        if line.strip() == key:
            print("Already bound:", path)
            return
        if re.match(rb"\s*StartupWMClass\s*=", line):
            raise SystemExit("Existing StartupWMClass preserved")
    newline = b"\r\n" if lines[start].endswith(b"\r\n") else b"\n"
    lines.insert(start + 1, key + newline)
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        candidate = Path(tmp) / path.name
        candidate.write_bytes(b"".join(lines))
        shutil.copymode(path, candidate)
        subprocess.run(["desktop-file-validate", candidate], check=True)
        backups = state / "cosmic-icon-fix"
        backups.mkdir(parents=True, exist_ok=True)
        backup = Path(tempfile.mkdtemp(prefix="launcher-", dir=backups)) / path.name
        shutil.copy2(path, backup)
        if path.is_symlink() or path.read_bytes() != original or backup.read_bytes() != original:
            raise SystemExit("Launcher changed during binding")
        os.replace(candidate, path)
        print("Backup:", backup)
        print("Bound:", path, window)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("desktop_id")
    parser.add_argument("window_id")
    args = parser.parse_args()
    for value in (args.desktop_id, args.window_id):
        if not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]*", value):
            parser.error("Expected an application identifier")
    bind(args.desktop_id.removesuffix(".desktop"), args.window_id)
