from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import install


class GridTests(unittest.TestCase):
    def test_migrate_old_shortcuts(self):
        with TemporaryDirectory() as d:
            home = Path(d)
            profile, custom = home / 'profile', home / 'custom'
            self.enterContext(patch.multiple(install, HOME=home, PROFILE=profile, CUSTOM=custom,
                                              BUTTON=home / 'button'))
            old = f"""{{(modifiers:[Super]):{install.GRID},
                      (modifiers:[Super],key:"space"):{install.LIGHT},
                      (modifiers:[Alt],key:"space"):{install.LIGHT},}}"""
            profile.write_text(old)
            custom.write_text(old.replace('@HOME@', d))
            for path, (_, data, _) in install.updates(False).items():
                entries = install.shortcuts.parse(data.decode())
                expected = install.shortcuts.parse(install.binding(path, install.GRID))
                for key in expected:
                    self.assertEqual(entries[key][0], expected[key][0])
                self.assertIn('cosmic-search-light', str(entries[frozenset(['Alt']), 'space'][0]))
            custom.write_text('{(modifiers:[Super],key:"slash"):Spawn("other"),}')
            with self.assertRaises(ValueError):
                install.updates(False)

    def test_update_restore(self):
        with TemporaryDirectory() as d:
            home = Path(d)
            profile, custom, button = [home / n for n in ('profile','custom','button')]
            text = '{(modifiers:[Super]):Disable,(modifiers:[Super],key:"slash"):Disable,(modifiers:[Super],key:"space"):System(AppLibrary),(modifiers:[Alt],key:"space"):Spawn("light"),}'
            profile.write_text(text)
            custom.write_text(text)
            button.write_text('Name=Applications\nExec=cosmic-app-library\nIcon=view-app-grid\n')
            self.enterContext(patch.multiple(install, HOME=home, PROFILE=profile, CUSTOM=custom,
                                            BUTTON=button, BIN=home/'bin/grid', LIB=home/'lib'))
            install.apply()
            self.assertIn('Spawn("light")', custom.read_text())
            self.assertIn(str(home), custom.read_text())
            self.assertIn('@HOME@', profile.read_text())
            self.assertFalse(install.updates(False))
            install.apply(True)
            self.assertEqual(custom.read_text(), text)
            self.assertEqual(profile.read_text(), text)
            self.assertIn('Exec=cosmic-app-library',button.read_text())
            custom.write_text(text.replace('System(AppLibrary)','Spawn("other")'))
            with self.assertRaises(ValueError):
                install.apply()
