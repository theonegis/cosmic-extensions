"""Simulate package transitions without modifying dpkg or the live panel."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import maintain as m


class Upgrade(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.lib = self.home/'.local/lib/cosmic-tabler-icons'
        self.lib.mkdir(parents=True)
        self.version = ['1', '1']
        for key, value in dict(LIB=self.lib, BINARY=self.lib/'cosmic-applets',
                               READY=self.lib/'ready.json', HOME=self.home).items():
            self.enterContext(patch.object(m, key, value))
        self.enterContext(patch.object(m, 'package', side_effect=lambda: self.version[:]))
        self.enterContext(patch.object(m, 'inputs', return_value={'assets':'initial'}))
        self.source = self.home/'product'
        self.source.write_bytes(b'working')
        self.publish()

    def publish(self):
        m.publish(self.source, dict(package=m.package(), inputs=m.inputs(), sha256=m.digest(self.source)))

    def test_unchanged_skips_build(self):
        with patch.object(m, 'build') as build:
            m.maintain()
            build.assert_not_called()
        self.assertTrue(m.valid(full=True))

    def test_upgrade_and_retry(self):
        self.version = ['2','2']
        self.assertFalse(m.valid())
        def failed(_):
            self.assertFalse(m.READY.exists())
            raise RuntimeError('compiler failure')
        with patch.object(m, 'build', side_effect=failed), self.assertRaises(RuntimeError):
            m.maintain()
        self.assertFalse(m.valid())
        self.assertEqual(m.BINARY.read_bytes(), b'working')
        self.source.write_bytes(b'new')
        with patch.object(m, 'build', side_effect=lambda _:self.publish()):
            m.maintain()
        self.assertTrue(m.valid(full=True))
        self.assertEqual(m.BINARY.read_bytes(), b'new')

    def test_version_changed_mid_build(self):
        previous = dict(package=m.package(), inputs=m.inputs(), sha256=m.digest(self.source))
        self.version = ['3', '3']
        with self.assertRaises(RuntimeError):
            m.publish(self.source, previous)
        self.assertFalse(m.valid())

    def test_staging_failure_then_success(self):
        weather = self.lib/'cosmic-weather'
        weather.write_bytes(b'independent weather release')
        recipe = self.home/'fixture'
        (recipe/'assets').mkdir(parents=True)
        for name in m.SCRIPTS:
            (recipe/name).touch()
        self.version = ['4+b1','4']
        script = recipe/'build-applets'
        script.write_text('exit 42')
        with patch.object(m, 'RECIPE', recipe), patch.object(m, 'HISTORY', self.source):
            with self.assertRaises(subprocess.CalledProcessError):
                m.maintain()
            self.assertFalse(m.valid())
            script.write_text('set -e; test "$1" = 4; echo updated > cosmic-applets')
            m.maintain()
        self.assertEqual(m.BINARY.read_bytes(), b'updated\n')
        self.assertEqual(weather.read_bytes(), b'independent weather release')
        self.assertTrue(m.valid(full=True))
        self.assertEqual(list((self.home/'.cache').iterdir()), [])

    def test_invalid_inputs_or_binary(self):
        m.inputs.return_value = {'assets':'changed'}
        self.assertFalse(m.valid(full=True))
        m.BINARY.write_bytes(b'broken!')
        self.assertFalse(m.valid())
        m.READY.write_text('not json')
        self.assertFalse(m.valid())

    def test_stock_fallback(self):
        # Capture the command in place of exec. Do not launch any desktop app.
        launcher=Path(__file__).resolve().parent/'launch'
        directory=self.lib/'maintenance'
        directory.mkdir()
        (directory/'maintain.py').write_text('raise SystemExit(1)')
        for program in ('cosmic-panel-button','cosmic-applet-network','cosmic-applet-notifications'):
            result=subprocess.check_output(
                ['bash','-c','exec() { echo "$1"; exit; }; source "$0" "$1"',launcher,program],
                env=dict(os.environ,HOME=str(self.home),COSMIC_PANEL_NAME='Panel'),text=True)
            self.assertEqual(result.strip(),'/usr/bin/'+program)


if __name__=='__main__':
    unittest.main()
