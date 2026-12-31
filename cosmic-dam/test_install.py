import tempfile
from pathlib import Path
from unittest import TestCase
from install import retire, OLD


class EntryTests(TestCase):
    def setUp(self):
        d=tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.home=Path(d.name)
        self.apps=self.home/'.local/share/applications'
        self.apps.mkdir(parents=True)
        self.bin=self.home/'.local/bin'
        self.bin.mkdir(parents=True)

    def test_cleanup_only_recognized_entries(self):
        for name,cmd in OLD.items():
            (self.bin/cmd[0]).touch(mode=0o755)
            (self.apps/(name+'.desktop')).write_text('[Desktop Entry]\nType=Application\nExec='+' '.join(cmd))
        keep=self.apps/'local.cosmic.Privacy.desktop'
        keep.write_text('panel')
        custom=self.apps/'io.github.BlurAppShell.desktop'
        custom.write_text('[Desktop Entry]\nType=Application\nExec=mine')
        retire(self.home)
        self.assertEqual(set(self.apps.iterdir()),{keep,custom})
