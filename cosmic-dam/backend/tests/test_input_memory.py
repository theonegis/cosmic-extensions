from pathlib import Path
import subprocess
import tempfile
from unittest import TestCase, mock

from dam import input_memory as addon, recovery, system

BACKEND = Path(__file__).resolve().parents[1]


class TestMemory(TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)

    def test_native_policy(self):
        exe = self.home/'unit'
        subprocess.run(['g++', '-std=c++20', '-O2', '-I', BACKEND/addon.SOURCE,
                        BACKEND/'tests/input-memory.cpp', '-o', exe], check=True)
        subprocess.run([exe], check=True)

    def test_no_legacy_unit(self):
        self.assertEqual(system.triggers('memory'), [])
        for path in addon.LEGACY:
            self.assertTrue(recovery.retired(str(path)))
        self.assertFalse(recovery.retired(str(addon.DESCRIPTOR)))
        with mock.patch.object(system, 'output', side_effect=AssertionError), \
             mock.patch.object(Path, 'home', return_value=self.home):
            self.assertEqual(system.status(keys={'memory'}), {'memory':'未安装'})

    @mock.patch.object(addon, 'controller')
    def test_control(self, call):
        path = self.home/addon.DESCRIPTOR
        path.parent.mkdir(parents=True)
        path.touch()
        on = '"Ready" s "True" "Enabled" s "True"'
        call.side_effect = [on, '', on.replace('"Enabled" s "True"', '"Enabled" s "False"')]
        self.assertEqual(addon.control(self.home, 'disable'), '已暂停')
        call.assert_any_call('SetConfig', 'sv', addon.URI, 'a{sv}', '1', 'Enabled', 's', 'False')

    @mock.patch.object(addon, 'controller', return_value='"Ready" s "False" "Enabled" s "True"')
    @mock.patch.object(addon.time, 'sleep')
    @mock.patch.object(subprocess, 'run', side_effect=AssertionError)
    def test_missing_window_events_keep_service(self, run, sleep, controller):
        with self.assertRaisesRegex(ValueError, '保留旧服务'):
            addon.retire(self.home, True)
        run.assert_not_called()

    def test_preserve_local_changes(self):
        self.assertFalse(addon.install(self.home, BACKEND, automatic=True))
        unit = self.home/addon.UNIT
        unit.parent.mkdir(parents=True)
        unit.write_text('custom')
        with self.assertRaisesRegex(ValueError, '自定义'):
            addon.legacy(self.home)
        path = self.home/addon.DESCRIPTOR
        path.parent.mkdir(parents=True)
        path.write_text('custom')
        with self.assertRaisesRegex(ValueError, '手动修改'):
            addon.install(self.home, BACKEND)
        self.assertEqual(path.read_text(), 'custom')

    @mock.patch.object(addon, 'legacy', return_value=False)
    @mock.patch.object(addon, 'build')
    @mock.patch.object(subprocess, 'run')
    @mock.patch.object(subprocess, 'check_output', return_value='5.1.19-1')
    @mock.patch.object(addon, 'retire')
    def test_paused_migration_and_upgrade(self, retire, query, run, build, legacy):
        build.return_value = self.home/'candidate'
        build.return_value.write_bytes(b'isolated')
        self.assertTrue(addon.install(self.home, BACKEND))
        retire.assert_called_once_with(self.home, False)
        self.assertEqual((self.home/addon.CONFIG).read_text(), 'Enabled=False\n')
        query.return_value = '5.1.20-1'
        self.assertFalse(addon.install(self.home, BACKEND, automatic=True))
        build.assert_called_once()
        (self.home/addon.CONFIG).write_text('Enabled=True\n')
        legacy.return_value = None
        query.side_effect = ['5.1.20-1', b'']
        build.return_value.write_bytes(b'updated')
        self.assertTrue(addon.install(self.home, BACKEND, automatic=True))
        self.assertEqual((self.home/addon.FOLDER/'libcosmicmemory.so').read_bytes(), b'updated')
        retire.assert_called_once()

    @mock.patch.object(addon, 'legacy', return_value=True)
    @mock.patch.object(addon, 'build')
    @mock.patch.object(subprocess, 'run')
    @mock.patch.object(subprocess, 'check_output', return_value='5.1.19-1')
    @mock.patch.object(addon, 'retire', side_effect=ValueError('no events'))
    @mock.patch.object(addon, 'control')
    def test_rollback(self, control, retire, query, run, build, legacy):
        unit = self.home/addon.UNIT
        unit.parent.mkdir(parents=True)
        unit.write_text('old service')
        build.return_value = self.home/'candidate'
        build.return_value.write_bytes(b'isolated')
        with self.assertRaisesRegex(ValueError, 'no events'):
            addon.install(self.home, BACKEND)
        control.assert_called_once_with(self.home, 'disable')
        self.assertEqual(unit.read_text(), 'old service')
        self.assertFalse((self.home/addon.DESCRIPTOR).exists())
        self.assertFalse(any((self.home/addon.FOLDER).iterdir()))
