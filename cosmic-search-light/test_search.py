import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import install


class ShortcutTest(unittest.TestCase):
    def test_apply_restore_in_temporary_home(self):
        with tempfile.TemporaryDirectory() as temp:
            home = Path(temp)
            profile, custom = home / 'profile', home / 'custom'
            text = '''{
    (modifiers: [Alt], key: "space"): System(Launcher),
    (modifiers: [Super]): Disable,
    (modifiers: [Super], key: "slash"): Disable,
    (modifiers: [Super], key: "Tab"): Spawn("existing switcher"),
    (modifiers: [Alt], key: "Tab"): Spawn("existing preview"),
}
'''
            profile.write_text(text)
            custom.write_text(text)
            with patch.multiple(install, PROFILE=profile, CUSTOM=custom, HOME=home,
                                LIB=home/'lib', BIN=home/'bin'/'light'):
                install.apply()
                install.apply()
                self.assertEqual(custom.read_text(), text.replace('System(Launcher)',
                    f'Spawn("{home}/.local/bin/cosmic-search-light")'))
                install.apply(True)
                self.assertEqual(profile.read_text(), text)
                self.assertEqual(custom.read_text(), text)
                app_grid = text.replace('{', '{ (modifiers: [Super], key: "space"): System(AppLibrary),', 1)
                profile.write_text(app_grid)
                custom.write_text(app_grid)
                install.apply()
                self.assertIn('System(AppLibrary)', custom.read_text())
                install.apply(True)
                self.assertEqual(custom.read_text(), app_grid)
                self.assertEqual(profile.read_text(), app_grid)
                private = app_grid.replace('System(AppLibrary)', 'Spawn("@HOME@/.local/bin/cosmic-app-grid")')
                profile.write_text(private)
                local = private.replace('@HOME@', str(home))
                custom.write_text(local)
                install.apply()
                install.apply(True)
                self.assertEqual(profile.read_text(), private)
                self.assertEqual(custom.read_text(), local)
                custom.write_text(text)
                customized = text.replace('System(Launcher)', 'Spawn("mine")')
                profile.write_text(customized)
                with self.assertRaises(ValueError):
                    install.apply()
                self.assertEqual(profile.read_text(), customized)
                self.assertEqual(custom.read_text(), text)


if __name__ == '__main__':
    unittest.main()
