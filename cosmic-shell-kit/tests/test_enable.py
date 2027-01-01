import tempfile
import unittest
from pathlib import Path
import sys
from unittest.mock import patch
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import enable

class Routes(unittest.TestCase):
    def test_unknown_desktop_prevents_partial_install(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            kit = root/'.local/lib/cosmic-shell-kit'
            kit.mkdir(parents=True)
            (kit/'managed').write_bytes(b'shell-kit-v1\n')
            for folder,name,dest in [('cosmic-overlays','cosmic-overlays',kit),
                                      ('cosmic-switcher','cosmic-switcher',root/'.local/bin')]:
                for path in [root/folder/'target/release'/name, dest/name]:
                    path.parent.mkdir(parents=True,exist_ok=True)
                    path.write_bytes(b'test')
            entry=root/'.local/bin/cosmic-files-applet'
            entry.write_bytes(b'mine')
            with patch.object(enable,'REPO',root),patch.object(enable,'linked',return_value=True), \
                    patch.object(enable.deploy,'verify'),patch.object(enable.subprocess,'run'):
                with self.assertRaises(ValueError):
                    enable.enable(root)
                self.assertFalse((kit/'overview').exists())
                self.assertEqual(entry.read_bytes(),b'mine')
                entry.unlink()
                enable.enable(root)
                enable.enable(root)
                self.assertEqual(entry.read_bytes(),(enable.ROOT/'desktop').read_bytes())
                self.assertTrue((kit/'overview').is_file())
                self.assertFalse((root/'.config').exists())
