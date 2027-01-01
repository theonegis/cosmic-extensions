import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from install import ROOT, install


class Installation(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.entry = self.home/'.local/bin/cosmic-panel'
        self.entry.parent.mkdir(parents=True)
        self.config = self.home/'.config'
        self.config.mkdir()

    def test_preserve_foreign_files(self):
        self.entry.write_bytes(b'custom')
        with self.assertRaises(ValueError):
            install(self.home)
        self.assertEqual(self.entry.read_bytes(), b'custom')
        self.entry.unlink()
        self.entry.symlink_to(self.home/'missing')
        with self.assertRaises(ValueError):
            install(self.home)

    def test_bypass(self):
        (self.config/'disable-cosmic-panel-ime').touch()
        install(self.home)
        install(self.home)
        self.assertEqual(self.entry.read_bytes(), (ROOT/'launcher').read_bytes())
        script = self.entry.read_text().replace('exec /usr/bin/cosmic-panel', 'echo stock')
        env = dict(HOME=str(self.home), XDG_RUNTIME_DIR=str(self.home), PATH=os.defpath)
        # Stand-in fails if the real helper would have started.
        helper = self.entry.with_name('cosmic-panel-frost')
        helper.write_text('#!/bin/sh\nexit 0\n')
        for marker in ('disable-cosmic-panel-frost','cosmic-stock-core'):
            path = self.config/marker
            if marker == 'cosmic-stock-core':
                path.touch()
            self.assertTrue(path.is_file())
            output = subprocess.check_output(['sh','-c',script,'test','arg'],env=env,text=True)
            self.assertEqual(output,'stock arg\n')
            path.unlink()
        with self.assertRaises(ValueError):
            install(self.home)
