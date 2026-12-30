import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import install
from appearance import panel_opacity
from search import calculate, command, file_command, file_results, parse


class SearchTest(unittest.TestCase):
    def test_panel_opacity(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / 'rules.json'
            for text, expected in [
                ('invalid', 0.64),
                ('{"layer:cosmic-switcher":{"enabled":false}}', 0.64),
                ('{"layer:cosmic-search-light":{"enabled":false}}', None),
                ('{"layer:cosmic-search-light":{"enabled":true,"opacity":2}}', 0.64),
                ('{"layer:cosmic-search-light":{"enabled":true,"opacity":63}}', 0.63),
            ]:
                path.write_text(text)
                self.assertEqual(panel_opacity(path), expected)

    def test_modes(self):
        self.assertEqual(parse('a firefox', 'files'), ('apps', 'firefox'))
        self.assertEqual(parse('abc', 'files'), ('files', 'abc'))
        self.assertEqual(parse('f '), ('files', ''))
        self.assertEqual(parse('＝ 2 + 3'), ('calc', '2 + 3'))
        self.assertEqual(parse('r echo abc'), ('run', 'echo abc'))

    def test_commands_are_arguments(self):
        self.assertEqual(command('echo "two words" | cat'), ['echo', 'two words', '|', 'cat'])
        with self.assertRaises(ValueError):
            command('echo "')

    def test_calc(self):
        for text, value in [('(18+6)*7', '168'), ('0.1+0.2', '0.3'), ('-2^2', '-4'),
                            ('2×（5−3）÷4', '1')]:
            self.assertEqual(calculate(text), value)
        for bad in ['open("file")', '2^1000000', '1/0', '42.__class__', '(2,' * 100]:
            with self.assertRaises((ValueError, ArithmeticError, SyntaxError)):
                calculate(bad)

    def test_files(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            folder = root / 'Team Notes'
            folder.mkdir()
            (folder / 'Project Brief.pdf').touch()
            (folder / '.private.pdf').touch()
            for pattern in ('"Project Brief"', '*.pdf', r'^Project.*\.pdf$', 'glob:*.pdf'):
                args = file_command(pattern + ' "Team Notes"', root)
                data = subprocess.check_output(args)
                self.assertEqual([r.title for r in file_results(data)], ['Project Brief.pdf'])
            self.assertIn('--', file_command('-a', root))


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
                                LIB=home/'lib', BIN=home/'bin'/'light', STATE=home/'state'):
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
