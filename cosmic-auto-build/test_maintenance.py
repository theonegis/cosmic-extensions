"""Run with python3 -B -m unittest from this directory on a COSMIC system."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import maintain as m
import install

SOURCE = m.ROOT


class TestMaintenance(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.home = Path(temp.name)
        self.enterContext(patch.dict(os.environ, HOME=str(self.home)))
        lib = self.home / ".local/lib"
        self.enterContext(patch.multiple(m, LIB=lib, ROOT=lib / "cosmic-auto-build"))
        for p in ["maintain.py", "compile.sh"]:
            m.atomic(m.ROOT / p, (SOURCE / p).read_bytes())

        m.atomic(m.ROOT / "test-default.sh", (SOURCE.parent / "quicklook/test-default.sh").read_bytes())

    def fixture(self, kind):
        t = m.Task(kind)
        for dst, src in zip(t.patches, m.PATCHES[kind]):
            m.atomic(dst, (SOURCE.parent / src).read_bytes())
        candidate = self.home / t.name
        m.atomic(candidate, b'#!/bin/sh\necho custom "$@"\n', 0o755)
        t.verify = lambda p: None
        t.build = lambda work, version: candidate
        return t

    def launch(self, kind):
        if kind == "comp":
            script = (SOURCE / "comp.block").read_text() + 'exec /usr/bin/cosmic-comp "$@"'
        else:
            script = (SOURCE / (kind + ".launcher")).read_text()
        script = script.replace("exec /usr/bin/cosmic-" + kind, "echo system")
        self.assertNotIn("exec /usr/bin/", script)
        return subprocess.check_output(["sh", "-c", script, "test", "a b"], text=True).strip()

    def test_stock_mode_and_resume(self):
        flag = self.home / ".config/cosmic-stock-core"
        flag.parent.mkdir()
        for kind in m.PATCHES:
            t = self.fixture(kind)
            t.maintain()
            flag.touch()
            self.assertEqual(self.launch(kind), "system a b")
            flag.unlink()
            self.assertEqual(self.launch(kind), "custom a b")

    def test_launcher_upgrade(self):
        folder = self.home / ".local/bin"
        comp = folder / "cosmic-comp"
        m.atomic(comp, (SOURCE / "comp.v1.block").read_bytes()+b'exec /usr/bin/cosmic-comp "$@"', 0o755)
        for kind in ("panel", "files", "files-applet"):
            launcher = (SOURCE / (kind.split("-")[0]+".launcher")).read_bytes()
            launcher = launcher.replace(b'   [ ! -e "$HOME/.config/disable-cosmic-files-window" ] &&\n', b'')
            if kind == "files-applet":
                launcher = launcher.replace(b"/cosmic-files", b"/cosmic-files-applet")
            m.atomic(folder / ("cosmic-"+kind), install.previous_launcher(launcher), 0o755)
        with patch.object(install, "HOME", self.home):
            updated = install.launchers()
            self.assertEqual(len(updated), 4)
            for path, data in updated.items():
                self.assertIn(b"cosmic-stock-core", data)
                m.atomic(path, data, 0o755)
            self.assertEqual(install.launchers(), updated)
            comp.write_bytes(updated[comp].replace(b"comp --valid", b"custom"))
            with self.assertRaises(ValueError):
                install.launchers()

    def test_no_drag_preload_on_failed_check(self):
        script = (SOURCE / "comp.block").read_text()
        script = 'export LD_PRELOAD="$HOME/.local/lib/cosmic-local-build/releases/drag/v/drag.so:other"\n'+script
        script += 'test -z "$LD_PRELOAD"'
        subprocess.run(["sh", "-c", script], check=True)

    def test_upgrade_failure_and_retry(self):
        for kind in m.PATCHES:
            t = self.fixture(kind)
            with patch.object(t, "inputs", return_value=["old", "old", {}]):
                t.maintain()
            self.assertEqual(self.launch(kind), "system a b")
            with patch.object(t, "build", side_effect=RuntimeError("build failed")):
                with self.assertRaises(RuntimeError):
                    t.maintain()
            self.assertFalse(t.ready.exists())
            self.assertEqual(self.launch(kind), "system a b")
            t.maintain()
            self.assertEqual(self.launch(kind), "custom a b")
            with patch.object(t, "build", side_effect=AssertionError):
                t.maintain()
            t.patches[0].write_bytes(b"updated")
            self.assertEqual(self.launch(kind), "system a b")
            t.maintain()
            t.binary.write_bytes(b"damaged")
            self.assertEqual(self.launch(kind), "system a b")

    def test_panel_launch_and_opt_out(self):
        t = self.fixture("panel")
        self.assertEqual(t.binary, m.LIB / "cosmic-panel-ime/cosmic-panel")
        self.assertEqual([p.name for p in t.patches], ["cosmic-panel-ime.patch", "popup-frame.patch"])
        self.assertEqual(self.launch("panel"), "system a b")
        t.maintain()
        self.assertTrue(t.valid(full=True))
        self.assertEqual(self.launch("panel"), "custom a b")
        marker = self.home / ".config/disable-cosmic-panel-ime"
        marker.parent.mkdir()
        marker.touch()
        self.assertEqual(self.launch("panel"), "system a b")
        marker.unlink()
        self.assertEqual(self.launch("panel"), "custom a b")

    def test_panel_deployment(self):
        panel = self.home / ".local/bin/cosmic-panel"
        script = (SOURCE / "panel.launcher").read_bytes()
        standalone = (SOURCE.parent / "cosmic-panel-ime/launcher").read_bytes()
        with patch.object(install, "HOME", self.home):
            self.assertEqual(install.panel_launcher(), {})
            m.atomic(panel, b"custom launcher", 0o755)
            self.assertEqual(install.panel_launcher(), {})
            for existing in (standalone, script):
                m.atomic(panel, existing, 0o755)
                self.assertEqual(install.panel_launcher(), {panel: script})

    def test_panel_patch_failure_preserves_installed_binary(self):
        t = self.fixture("panel")
        t.maintain()
        before = t.binary.read_bytes()
        t.patches[0].write_bytes(b"changed")
        with patch.object(t, "build", side_effect=subprocess.CalledProcessError(1, "patch")):
            with self.assertRaises(subprocess.CalledProcessError):
                t.maintain()
        self.assertEqual(t.binary.read_bytes(), before)
        self.assertEqual(self.launch("panel"), "system a b")
        self.assertFalse(t.ready.exists())

    def test_desktop_independent_of_preview(self):
        desktop = self.fixture("files-applet")
        regular = self.fixture("files")
        desktop.maintain()
        regular.maintain()
        self.assertEqual(self.launch("files-applet"), "custom a b")
        self.assertEqual(self.launch("files"), "custom a b")
        (m.ROOT / "preview.patch").write_bytes(b"changed")
        self.assertTrue(desktop.valid(full=True))
        self.assertFalse(regular.valid())
        self.assertEqual(self.launch("files"), "system a b")
        regular.maintain()
        desktop.binary.write_bytes(b"damaged")
        self.assertFalse(desktop.valid(full=True))
        self.assertTrue(regular.valid(full=True))
        desktop.maintain()
        flag = self.home / ".config/disable-cosmic-desktop-icons"
        flag.parent.mkdir()
        flag.touch()
        self.assertEqual(self.launch("files-applet"), "system a b")
        self.assertEqual(self.launch("files"), "custom a b")

    def test_cube_is_scoped_to_horizontal_transition_recipe(self):
        comp = m.Task("comp")
        cube = m.ROOT / "workspace-cube.patch"
        self.assertIn(cube, comp.patches)
        self.assertEqual(comp.patches.count(cube), 1)
        self.assertEqual(m.RULES[cube.stem][0], "功能定制")
        for kind in ("panel", "files", "files-applet"):
            self.assertNotIn(cube, m.Task(kind).patches)
        for path in comp.patches:
            m.atomic(path, b"test")
        before = comp.inputs()
        m.atomic(cube, b"new")
        self.assertNotEqual(comp.inputs(), before)
        self.assertEqual(comp.patches, m.Task("comp", launch=True).patches)

    def test_layer_override_on_demand(self):
        comp = self.fixture("comp")
        self.assertNotIn("panel-blur.patch", comp.inputs()[2])
        comp.maintain()
        rules = self.home / ".config/blur-app-shell/rules.json"
        m.atomic(rules, b'{"layer:cosmic-switcher":{"enabled":true}}')
        m.atomic(m.ROOT/"panel-blur.patch", b"optional")
        requested = m.Task("comp")
        self.assertIn("panel-blur.patch", requested.inputs()[2])
        self.assertFalse(requested.valid())
        self.assertEqual(self.launch("comp"), "custom a b")
        requested.verify = comp.verify
        requested.build = comp.build
        requested.maintain()
        self.assertEqual(self.launch("comp"), "custom a b")
        rules.write_text('{"layer:cosmic-switcher":{"enabled":false}}')
        self.assertFalse(m.Task("comp").valid())
        self.assertEqual(self.launch("comp"), "custom a b")

    def test_package_change_during_build(self):
        for kind in m.PATCHES:
            t = self.fixture(kind)
            with patch.object(t, "inputs", side_effect=[["1", "1", {}], ["2", "2", {}]]):
                with self.assertRaises(ValueError):
                    t.maintain()
            self.assertFalse(t.ready.exists())
            self.assertFalse(t.binary.exists())

    def test_rejected_candidate(self):
        for kind in m.PATCHES:
            t = self.fixture(kind)
            with patch.object(t, "verify", side_effect=ValueError):
                with self.assertRaises(ValueError):
                    t.maintain()
            self.assertEqual(self.launch(kind), "system a b")

    def test_native_handoff_and_regression(self):
        t = self.fixture("panel")
        t.maintain()
        before = t.binary.read_bytes()
        t.decisions = {p.name: "upstream" for p in t.patches}
        t.publish(None, t.inputs())
        self.assertTrue(t.native())
        self.assertEqual(self.launch("panel"), "system a b")
        with patch.object(t, "build", side_effect=AssertionError):
            t.maintain()
        self.assertEqual(before, t.binary.read_bytes())
        t.patches[-1].write_text("updated")
        self.assertFalse(t.native())
        t.maintain()
        self.assertEqual(self.launch("panel"), "custom a b")

    def test_exact_upstream_and_conflict(self):
        src = self.home / "src"
        src.mkdir()
        f = src / "a"
        data = b"--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n head\n-old\n+new\n tail\n"
        for value, choice in [("old", "apply"), ("new", "upstream"), ("unknown", None)]:
            content = "head\n"+value+"\ntail\n"
            f.write_text(content)
            if choice:
                self.assertEqual(m.decide(src, data, "sample"), choice)
            else:
                with self.assertRaises(ValueError):
                    m.decide(src, data, "sample")
            self.assertEqual(f.read_text(), content)
            self.assertEqual(list(src.iterdir()), [f])
        f.write_text("head\nold\ntail\nhead\nnew\ntail\n")
        with self.assertRaises(ValueError):
            m.decide(src, data, "sample")

    def test_native_open_preserves_other_rules(self):
        src = self.home / "src"
        src.mkdir()
        (src/"item").write_text("a\n")
        paths = [src/"default-open.patch",src/"desktop.patch"]
        paths[0].write_text("incompatible original")
        paths[1].write_text("--- a/item\n+++ b/item\n@@ -1 +1 @@\n-a\n+b\n")
        self.assertEqual(m.apply_patches(src, paths, native_open=True),
                         {"default-open.patch":"tested","desktop.patch":"apply"})
        self.assertEqual((src/"item").read_text(), "b\n")

    def test_coverage(self):
        names = {Path(p).stem for paths in m.PATCHES.values() for p in paths}
        self.assertEqual(set(m.RULES), names | {"panel-blur"})
