"""Run with python3 -B -m unittest from this directory on a COSMIC system."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import maintain as m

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

    def fixture(self, kind):
        t = m.Task(kind)
        for dst, src in zip(t.patches, m.PATCHES[kind]):
            m.atomic(dst, (SOURCE.parent / src).read_bytes())
        candidate = self.home / t.name
        m.atomic(candidate, b'#!/bin/sh\necho custom "$@"\n', 0o755)
        if t.applet:
            m.atomic(candidate.with_name(t.applet.name), candidate.read_bytes(), 0o755)
        t.verify = lambda p: None
        t.build = lambda work, version: candidate
        return t

    def launch(self, kind):
        if kind == "comp":
            script = (SOURCE / "comp.block").read_text() + 'exec /usr/bin/cosmic-comp "$@"'
        else:
            script = (SOURCE / "files.launcher").read_text()
        script = script.replace("exec /usr/bin/cosmic-" + kind, "echo system")
        self.assertNotIn("exec /usr/bin/", script)
        return subprocess.check_output(["sh", "-c", script, "test", "a b"], text=True).strip()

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

    def test_desktop_applet(self):
        t = self.fixture("files")
        t.maintain()
        self.assertTrue(t.valid(full=True))
        t.applet.write_bytes(b"damaged")
        self.assertFalse(t.valid())
        t.maintain()
        self.assertTrue(t.valid(full=True))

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
