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

    def test_banner_entry_requires_managed_install_and_matching_legacy_digest(self):
        import install
        import json
        with tempfile.TemporaryDirectory() as tmp, patch.object(install,'linked',return_value=True):
            home = Path(tmp)
            kit = home/'.local/lib/cosmic-shell-kit'
            kit.mkdir(parents=True)
            entry = home/'.local/bin/cosmic-notifications'
            entry.parent.mkdir(parents=True)
            entry.write_bytes(b'custom')
            binary = home/'target/release/cosmic-shell-kit'
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b'kit')
            with self.assertRaises(ValueError):
                install.banners(home,binary)
            for name in ('managed','enabled'):
                (kit/name).touch()
            record = home/'.local/state/desktop-appearance-manager/native/notifications.json'
            record.parent.mkdir(parents=True)
            record.write_text(json.dumps({'sha256': install.digest(b'old')}))
            with self.assertRaises(ValueError):
                install.banners(home,binary)
            self.assertEqual(entry.read_bytes(),b'custom')
            self.assertFalse((kit/'banners').exists())
            entry.write_bytes(b'old')
            install.banners(home,binary)
            install.banners(home,binary)
            self.assertEqual(entry.read_bytes(),(install.ROOT/'cosmic-notifications').read_bytes())
            self.assertEqual((kit/'banners').read_text(),install.digest(entry.read_bytes()))
            self.assertFalse((home/'.config').exists())
