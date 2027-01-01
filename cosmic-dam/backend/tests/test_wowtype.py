from configparser import ConfigParser
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SOURCE = Path(__file__).resolve().parents[1] / 'maintenance/scripts/cosmic-wowtype-settings'


class TestWowtype(unittest.TestCase):
    def check_images(self, folder):
        config = ConfigParser()
        config.read(folder / 'theme.conf')
        for section in config.values():
            if 'Image' in section:
                self.assertTrue((folder / section['Image']).is_file(), section['Image'])
        self.assertEqual(config['InputPanel/Background']['Image'], 'panel.svg')
        self.assertEqual(config['InputPanel/Highlight']['Color'], '#0EAF76')
        return config

    def test_offline_install(self):
        with tempfile.TemporaryDirectory() as home:
            def install():
                return subprocess.check_output(
                    [sys.executable, SOURCE / 'maintain', '--offline'],
                    env=dict(os.environ, HOME=home), text=True)

            install()
            for theme in ('wowtype-svg', 'wowtype-svg-dark'):
                with self.subTest(theme=theme):
                    # The bundled theme must also work without any vendor images.
                    self.check_images(SOURCE / 'themes' / theme)
                    dest = Path(home) / '.local/share/fcitx5/themes' / theme
                    config = self.check_images(dest)
                    vendor = Path('/usr/share/fcitx5/themes') / theme.replace('-svg', '')
                    for section, asset in [('Highlight', 'highlight'), ('PrevPage', 'prev'), ('NextPage', 'next')]:
                        png = vendor / (asset + '.png')
                        selected = config['InputPanel/' + section]['Image']
                        if png.is_file():
                            self.assertEqual(selected, png.name)
                            self.assertEqual((dest / png.name).read_bytes(), png.read_bytes())
                        else:
                            self.assertEqual(selected, asset + '.svg')
            self.assertEqual(install().strip(), 'Updated: none')

    def test_status_hub_owns_icons_without_changing_candidate_fonts(self):
        import xml.etree.ElementTree as ET
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            def apply():
                subprocess.check_output([sys.executable, SOURCE / 'maintain', '--offline'],
                                        env=dict(os.environ, HOME=tmp))
            apply()
            icons = home / '.local/share/fcitx5/dam-tray'
            self.assertFalse(icons.exists())
            source=Path(__file__).resolve().parents[3]/'cosmic-status-hub/icons'
            icons_svg=[(source/(name+'.svg')).read_bytes() for name in ('zh','en','us')]
            self.assertEqual(len(set(icons_svg)),3)
            for svg in icons_svg:
                self.assertEqual(ET.fromstring(svg).attrib['stroke'], 'currentColor')
            config = home / '.config/fcitx5/conf/classicui.conf'
            original = config.read_bytes()
            mode = home / '.config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark'
            mode.parent.mkdir(parents=True)
            mode.write_text('true')
            apply()
            self.assertFalse(icons.exists())
            self.assertEqual(config.read_bytes(), original)
