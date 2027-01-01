import tempfile
import unittest
from pathlib import Path

import install


class Tests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_native_migration_keeps_unrecognized_files(self):
        import json
        import runpy
        from unittest.mock import patch

        plan = runpy.run_path(str(install.ROOT / "install-native.py"))["retire_plan"]
        local = self.root / ".local"
        lib = local / "lib"
        base = lib / "cosmic-auto-build"
        exe = lib / "blur-app-shell/cosmic-comp"
        install.write(exe, b"local comp")
        patches = {}
        for name in ("snap-size.patch", "workspace-cube.patch", "app-blur.patch", "nudge.patch"):
            install.write(base / name, name.encode())
            patches[name] = install.digest(name.encode()).decode()
        record = {"inputs": ["version", {}, patches], "sha256": install.digest(exe.read_bytes()).decode()}
        install.write(base / "comp.json", json.dumps(record).encode())
        install.write(base / "panel.json", b"other task")
        with patch.dict(plan.__globals__, LOCAL=local, LIB=lib, RECIPES=base,
                        UNITS=self.root / ".config/systemd/user"):
            launcher, stock, targets = plan()
            self.assertIn(exe, targets)
            self.assertEqual(set(targets), {exe, base / "comp.json"} | {base / n for n in patches})
            self.assertIn(b"/usr/bin/cosmic-comp", stock)
            install.write(launcher, b"custom launcher")
            with self.assertRaises(ValueError):
                plan()
            install.write(launcher, stock)
            exe.write_bytes(b"custom build")
            with self.assertRaises(ValueError):
                plan()
            self.assertEqual(exe.read_bytes(), b"custom build")
    @unittest.skipUnless(install.UI_BINARY.exists(), "build settings first")
    def test_ui_upgrade_guards(self):
        gui_path = self.root / ".local/bin/blur-app-shell"
        original = b"managed settings"
        stamp = self.root / ".local/state/blur-app-shell/settings.sha256"
        install.write(stamp, install.digest(original))
        install.write(gui_path, original)
        preserved = [self.root / rel for rel in (
            ".local/bin/cosmic-comp", ".config/blur-app-shell/rules.json",
            ".local/share/applications/io.github.BlurAppShell.desktop")]
        for path in preserved:
            install.write(path, b"preserve")
        install.update_ui(self.root)
        install.update_ui(self.root)
        self.assertEqual(gui_path.read_bytes(), install.UI_BINARY.read_bytes())
        self.assertEqual(stamp.read_bytes(), install.digest(gui_path.read_bytes()))
        gui_path.write_bytes(b"custom")
        with self.assertRaises(SystemExit):
            install.update_ui(self.root)
        self.assertEqual(gui_path.read_bytes(), b"custom")
        for path in preserved:
            self.assertEqual(path.read_bytes(), b"preserve")

if __name__ == "__main__":
    unittest.main()
