from pathlib import Path
import os
import json
import subprocess
from unittest import skipUnless
from tempfile import TemporaryDirectory
from unittest import TestCase, mock

from dam import fcitx_modules, packages, performance, system

WRAPPER = Path(os.environ.get('LINUX_CONFIG_TWEAK', Path(__file__).resolve().parents[4]/'linux-config-tweak'))/'wps-office/ime/fcitx5-wps'


@skipUnless(WRAPPER.is_file(), "optional WPS launcher integration")
class WpsModuleTests(TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.task = fcitx_modules.Task(self.home, 'fcitx-wps')
        self.task.root.mkdir(parents=True)
        self.task.wrapper.parent.mkdir(parents=True, exist_ok=True)
        config = Path(__file__).resolve().parents[1]/'maintenance/scripts/cosmic-wowtype-settings/integration.conf'
        self.task.wrapper.with_name('integration.conf').write_bytes(config.read_bytes())
        # Run the real launch decision without starting an input method.
        self.task.wrapper.write_text(WRAPPER.read_text().replace(
            'exec /usr/bin/fcitx5 "$@"', 'echo "$FCITX_ADDON_DIRS"'))
        self.task.wrapper.chmod(0o755)
        (self.home/'dpkg-query').write_text('#!/bin/sh\necho "installed $VERSION"\n')
        (self.home/'dpkg-query').chmod(0o755)
        for name in self.task.addon.assets:
            (self.task.root/name).write_text('recipe')
        self.version = '5.1.19-1'
        for target, kwargs in [
            ('dam.fcitx_modules.installed', dict(side_effect=self.versions)),
            ('dam.fcitx_modules.packages.installing', dict(return_value=False)),
        ]:
            patch = mock.patch(target, **kwargs)
            patch.start()
            self.addCleanup(patch.stop)
        build = mock.patch.object(fcitx_modules, 'build', return_value=b'release')
        self.build = build.start()
        self.addCleanup(build.stop)

    def versions(self, key):
        return {n.split(':')[0]:[self.version, self.version] for n in packages.INPUTS[key]}

    def launcher(self):
        return subprocess.check_output([self.task.wrapper], text=True, env={
            'VERSION':self.version, 'HOME':str(self.home),
            'PATH':str(self.home)+':/usr/bin:/bin'}).strip().split(':')

    def test_no_tray_dependency(self):
        self.task.maintain()
        self.task.wrapper.with_name('integration.conf').unlink()
        self.assertTrue(self.task.configured())
        self.assertEqual(self.launcher()[0],str(self.task.path(self.version).parent))
        self.assertNotIn('fcitx-tray',fcitx_modules.ADDONS)

    def test_only_installed_versions_trigger_build(self):
        rows = {'fcitx5-modules:amd64':'installed\t5.1.19-1'}
        packages.publish(rows, 1, self.home)
        rows['fcitx5-modules:amd64'] = 'unpacked\t5.1.20-1'
        self.assertEqual(packages.publish(rows, 2, self.home), [])
        rows['fcitx5-modules:amd64'] = 'installed\t5.1.20-1'
        self.assertEqual(packages.publish(rows, 3, self.home), ['fcitx-wps', 'clients'])
        self.assertEqual(packages.publish(rows, 4, self.home), [])
        unit = 'cosmic-local-build@fcitx-wps'
        self.assertEqual(system.triggers('fcitx-wps'), [unit+'.timer', unit+'.path'])
        config = dict(performance.configs())
        self.assertIn('flock', config[unit+'.service'])
        self.assertIn('OnUnitInactiveSec=6h', config[unit+'.timer'])

    def test_upgrade_without_redundant_build(self):
        self.task.maintain()
        self.task.maintain()
        self.build.assert_called_once()
        self.assertNotIn(str(self.task.wrapper.parent), self.launcher())
        self.assertTrue(self.task.matches(self.version))
        self.version = '1:5.1.20-2'
        self.assertFalse(self.task.matches(self.version))
        self.assertEqual(self.launcher(), [''])
        self.task.maintain()
        self.assertEqual(self.build.call_count, 2)
        self.assertEqual(self.launcher()[0], str(self.task.path(self.version).parent))
        self.assertNotIn(str(self.task.wrapper.parent), self.launcher())

    def test_corruption_and_recipe_change(self):
        self.task.maintain()
        self.task.path(self.version).write_bytes(b'bad')
        self.assertEqual(self.launcher(), [''])
        self.task.maintain()
        (self.task.root/'candidates.cpp').write_text('changed')
        self.task.maintain()
        self.assertEqual(self.build.call_count, 3)
        self.assertTrue(self.task.matches(self.version))

    def test_failure_and_package_race_leave_previous_artifact_intact(self):
        self.task.maintain()
        previous = self.task.path(self.version)
        self.version = '5.1.20-1'
        self.build.side_effect = subprocess.CalledProcessError(1, 'patch')
        with self.assertRaises(subprocess.CalledProcessError):
            self.task.maintain()
        self.assertEqual(self.launcher(), [''])
        target = self.task.path(self.version)
        def upgrade(*args):
            self.version = '5.1.21-1'
            return b'stale'
        self.build.side_effect = upgrade
        with self.assertRaises(ValueError):
            self.task.maintain()
        self.assertFalse(target.exists())
        self.assertEqual(previous.read_bytes(), b'release')

    def test_broken_descriptor_and_legacy_module_ignored(self):
        legacy = self.task.root/'modules'/self.version
        legacy.mkdir(parents=True)
        (legacy/'libclassicui.so').write_bytes(b'old')
        self.task.maintain()
        self.assertNotIn(str(legacy), self.launcher())
        descriptor = self.task.path(self.version).parent/fcitx_modules.DESCRIPTOR
        descriptor.write_text('changed')
        self.assertEqual(self.launcher(), [''])
        self.assertFalse(self.task.matches(self.version))
        self.task.maintain()
        self.assertTrue(self.task.matches(self.version))

    def test_custom_module_is_preserved(self):
        legacy = self.task.wrapper.parent/'libclassicui.so'
        legacy.write_bytes(b'custom')
        with self.assertRaises(ValueError):
            self.task.maintain()
        self.build.assert_not_called()
        self.assertEqual(legacy.read_bytes(), b'custom')

    def test_retire_only_after_all_sessions_switch(self):
        folder = self.task.root/'modules'
        old = folder/self.version
        old.mkdir(parents=True)
        (folder/'ready.json').write_text(json.dumps({
            'recipe':{'build-classicui':'a', 'classicui.patch':'b'}, 'packages':self.versions('fcitx-wps')}))
        binary = old/'libclassicui.so'
        binary.write_bytes(b'old')
        checksum = old/'sha256'
        checksum.write_text(f'{fcitx_modules.digest(binary)}  libclassicui.so\n')
        proc = self.home/'proc'
        with mock.patch.object(self.task, 'active', side_effect=lambda v: fcitx_modules.Task.active(self.task,v,proc)):
            self.task.maintain()
            self.assertTrue(binary.exists())
            new = self.task.path(self.version)
            line = f'00-ff r--p 00000000 00:01 {new.stat().st_ino} {new}\n'
            for pid in ('1','2'):
                (proc/pid).mkdir(parents=True)
                (proc/pid/'comm').write_text('fcitx5\n')
            (proc/'1/maps').write_text(line)
            (proc/'2/maps').write_text(line.replace(str(new),str(binary)))
            self.task.maintain()
            self.assertTrue(binary.exists())
            (proc/'2/maps').write_text(line + line.replace(str(new),str(binary)))
            self.task.maintain()
            self.assertTrue(binary.exists())
            (proc/'2/maps').write_text(line)
            binary.write_bytes(b'custom')
            self.task.maintain()
            self.assertEqual(binary.read_bytes(),b'custom')
            binary.write_bytes(b'old')
            self.task.maintain()
            self.assertFalse(folder.exists())
            self.assertTrue(new.exists())
