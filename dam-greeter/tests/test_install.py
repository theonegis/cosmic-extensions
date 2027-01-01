from pathlib import Path
import runpy
import tomllib
import unittest

module = runpy.run_path(str(Path(__file__).resolve().parents[1]/'install.py'))
rewrite = module['rewrite']
original = module['STOCK']
installed = module['ENTRY']
text = """# preserve
[terminal]
vt = "1"
[general]
service = "cosmic-greeter"
[default_session]
command = "cosmic-greeter-start" # retain
user = "cosmic-greeter"
"""


class TestLogin(unittest.TestCase):
    def test_restore(self):
        new = rewrite(text,original,installed)
        self.assertEqual(tomllib.loads(new)['default_session']['command'],installed)
        self.assertEqual(rewrite(new,installed,original),text)

    def test_keep_custom_settings(self):
        for changed in (text.replace(original,'custom'),text.replace('user = "cosmic-greeter"','user = "other"')):
            with self.assertRaises(ValueError):
                rewrite(changed,original,installed)

    def test_reject_ambiguous(self):
        with self.assertRaises(ValueError):
            rewrite(text+'[other]\ncommand = "cosmic-greeter-start"\n',original,installed)
