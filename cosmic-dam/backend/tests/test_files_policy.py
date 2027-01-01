import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from dam.hub import marker


class FilesPolicy(unittest.TestCase):
    def test_bennu_keeps_desktop(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            runner = home/'.local/lib/cosmic-auto-build/maintain.py'
            runner.parent.mkdir(parents=True)
            runner.write_text('import sys; print(sys.argv[1])')
            for on, target in [(True,'files'),(False,'已停用 COSMIC Files 窗口补丁'),(True,'files')]:
                marker(home,'files-window',on)
                actual = subprocess.check_output(['sh', Path(__file__).resolve().parents[1]/'maintain-files'],
                                                 env=dict(os.environ, HOME=tmp), text=True)
                self.assertEqual(actual.splitlines()[-1],target)
