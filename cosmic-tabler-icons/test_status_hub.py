from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image
import status_hub as hub


class StatusHub(unittest.TestCase):
    def test_unsafe_names_and_input_methods(self):
        for name in ('Fcitx','fcitx5','org.fcitx.Fcitx5','WowType','Rime','../other','/tmp/x','..',''):
            self.assertIsNone(hub.key(name))
        self.assertEqual(hub.key('ChatGPT.desktop'), 'chatgpt')

    def test_skip_unchanged_and_remove_stale_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root/'app.png'
            src.write_bytes(b'first')
            names = {'app':src, 'alias':src}
            with patch.object(hub, 'launchers', return_value=names), patch.object(
                    hub, 'artwork', side_effect=lambda path: path.read_bytes()) as render:
                hub.sync(root)
                hub.sync(root)
                render.assert_called_once()
                icons = root/'launcher-icons'
                custom = icons/'other.png'
                custom.write_bytes(b'custom')
                names.pop('alias')
                src.write_bytes(b'second')
                hub.sync(root)
                self.assertFalse((icons/'alias.png').exists())
                self.assertEqual((icons/'app.png').read_bytes(), b'second')
                hub.remove(root)
                self.assertEqual(list(icons.iterdir()), [custom])

    def test_non_square(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'padded.png'
            image = Image.new('RGBA', (160, 90))
            image.paste('blue', (10, 24, 90, 64))
            image.save(path)
            import io
            result = Image.open(io.BytesIO(hub.artwork(path)))
            box = result.getchannel('A').point(lambda a: 255 if a >= 128 else 0).getbbox()
            self.assertEqual(box, (8, 36, 120, 92))

    def test_installed_tray_aliases(self):
        import shutil
        if not shutil.which('flatpak'):
            self.skipTest('Flatpak unavailable')
        # Validate real launcher aliases when the corresponding apps are installed.
        names = hub.launchers()
        for alias, desktop in [('bilimusic-desktop', 'bilimusic'), ('qing', 'wps-office-prometheus')]:
            if desktop in names:
                self.assertEqual(names[alias], names[desktop])
        self.assertNotIn('fcitx', names)
