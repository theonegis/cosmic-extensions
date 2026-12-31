import unittest
from maintain import layout,PLUGIN

class LayoutTests(unittest.TestCase):
    def test_after_weather(self):
        for app in ('io.github.CosmicWeather','local.Tabler.TopbarWeather'):
            source=f'Some(["clock", "{app}", "keep"])'
            updated=layout(source)
            self.assertEqual(updated.split('"')[1::2],['clock',app,PLUGIN,'keep'])
            self.assertEqual(layout(updated),updated)
            self.assertEqual(layout(updated,True).split('"')[1::2],['clock',app,'keep'])
    def test_ambiguous(self):
        for text in ['Some(["clock"])','None','Some(["io.github.CosmicWeather","local.Tabler.TopbarWeather"])']:
            with self.assertRaises(ValueError):
                layout(text)


class EntryTests(unittest.TestCase):
    def test_gui_replaces_settings_only(self):
        import os
        import tempfile
        from pathlib import Path
        from unittest.mock import patch
        import maintain as m

        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            center = home/'plugins_center'
            original = 'Some(["local.Tabler.TopbarWeather","local.cosmic.Privacy"])'
            center.write_text(original)
            (home/'cosmic-privacy').mkdir()
            (home/'cosmic-privacy/status.json').write_text('{}')
            gui = home/'.local/lib/desktop-appearance-manager/dam-gui'
            apps = home/'.local/share/applications'
            settings = apps/'local.cosmic.PrivacySettings.desktop'
            with (patch.multiple(m, HOME=home, UNITS=home/'units', CENTER=center),
                  patch.object(m,'publish'), patch.object(m,'ctl'),
                  patch.dict(os.environ, XDG_RUNTIME_DIR=tmp)):
                m.setup(False)
                self.assertTrue(settings.exists())
                settings.unlink()
                gui.parent.mkdir(parents=True)
                gui.touch(mode=0o755)
                m.setup(False)
                self.assertFalse(settings.exists())
                self.assertIn('X-CosmicApplet=true',(apps/'local.cosmic.Privacy.desktop').read_text())
                self.assertEqual(center.read_text(),original)
