"""Exercise the weather scripts offline, without compiling or installing anything."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class WeatherRelease(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        for script in ('weather.sh', 'package.sh'):
            shutil.copy(Path(__file__).with_name(script), self.root)
        self.weather = self.root/'build/weather'
        self.debug = self.weather/'target/debug/cosmic-weather'
        self.release = self.weather/'target/release/cosmic-weather'
        self.staged = self.root/'build/bin/cosmic-weather'
        self.debug.parent.mkdir(parents=True)
        self.staged.parent.mkdir()
        shutil.copy('/usr/bin/false', self.debug)
        shutil.copy('/usr/bin/true', self.staged.with_name('cosmic-applets'))
        self.env = dict(os.environ, PATH=f'{self.root}:/usr/bin:/bin',
                        CARGO_TARGET_DIR=str(self.root/'shared'), JOBS='3')

    def test_build_uses_private_release_directory(self):
        cargo = self.root/'cargo'
        cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > args\n')
        cargo.chmod(0o755)
        subprocess.run([self.root/'weather.sh'], env=self.env, check=True)
        args = (self.weather/'args').read_text().splitlines()
        self.assertEqual(args[:2], ['+stable', 'build'])
        self.assertIn('--release', args)
        self.assertIn('--frozen', args)
        self.assertIn('-j3', args)
        target = self.weather/args[args.index('--target-dir') + 1]
        self.assertEqual(target.resolve(), self.weather/'target')

    def test_package_ignores_existing_debug_binary(self):
        self.release.parent.mkdir()
        shutil.copy('/usr/bin/true', self.release)
        subprocess.run([self.root/'package.sh'], env=self.env, check=True)
        expected = self.root/'stripped'
        subprocess.run(['strip', '-o', expected, self.release], check=True)
        self.assertEqual(self.staged.read_bytes(), expected.read_bytes())
        self.assertTrue(os.access(self.staged, os.X_OK))

    def test_package_requires_release(self):
        result = subprocess.run([self.root/'package.sh'], env=self.env, capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(self.staged.exists())

    def test_package_propagates_weather_link_check_failure(self):
        self.release.parent.mkdir()
        shutil.copy('/usr/bin/true', self.release)
        ldd = self.root/'ldd'
        ldd.write_text('#!/bin/sh\ncase "$2" in */cosmic-weather) exit 1;; esac\n')
        ldd.chmod(0o755)
        result = subprocess.run([self.root/'package.sh'], env=self.env)
        self.assertNotEqual(result.returncode, 0)
