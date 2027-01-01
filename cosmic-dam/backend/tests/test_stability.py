import json
from pathlib import Path
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from dam import health as h, recovery as r, system


class Stability(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        state = self.home/'.local/state/desktop-appearance-manager'
        self.enterContext(patch.multiple(r,HOME=self.home,STATE=state,STORE=state/'snapshots'))
        self.enterContext(patch.multiple(h,HOME=self.home,STATE=state,AUTO=self.home/'.local/lib/cosmic-auto-build'))
        self.version = self.enterContext(patch.object(h,'versions',return_value={'cosmic-comp':'1'}))
        self.name = '.config/desktop-appearance-manager/profile.toml'
        self.file = self.home/self.name
        self.file.parent.mkdir(parents=True)
        self.file.write_text('original')

    def snap(self, *names):
        return r.save(dict(files={p:r.describe(self.home/p) for p in names},
                           packages=h.versions()),'用户快照')

    def test_inventory_shares_user_query_and_separates_persistent_switches(self):
        rows = ('Id=dam-dwt.service\nLoadState=loaded\n\n'
                'Id=dam-dwt.path\nActiveState=active\nUnitFileState=disabled\n\n'
                'Id=dam-report.path\nUnitFileState=enabled\n\n'
                'Id=dam-packages.path\nUnitFileState=static\n\n'
                'Id=unmanaged.path\nUnitFileState=enabled')
        with patch.object(system,'output',side_effect=lambda _,scope,*args: rows if scope=='--user' else '') as show, \
             patch.object(h,'core',return_value={}), patch('dam.input_memory.status',return_value='待加载'):
            data=r.inventory()
        self.assertEqual(show.call_count,2)
        user,root=show.call_args_list
        self.assertIn('dam-report.path',user.args)
        self.assertNotIn('dam-greeter.path',user.args)
        self.assertIn('dam-greeter.path',root.args)
        self.assertEqual(data['tasks']['dwt'],'已启用')
        self.assertEqual(data['tasks']['greeter'],'无法连接')
        self.assertEqual(data['triggers'],{'dam-dwt.path':False,'dam-report.path':True})

    def test_inventory_and_undo(self):
        files,refs = r.collect()
        self.assertIn(self.name,files)
        key = self.snap(self.name)
        self.file.write_text('new')
        r.restore(key)
        self.assertEqual(self.file.read_text(),'new')
        r.restore(key,True)
        self.assertEqual(self.file.read_text(),'original')
        undo = next(p.stem for p in r.STORE.glob('*.json') if p.stem!=key)
        r.restore(undo,True)
        self.assertEqual(self.file.read_text(),'new')

    def test_missing_and_marker(self):
        flag = '.config/cosmic-stock-core'
        key = self.snap(self.name,flag)
        self.file.unlink()
        (self.home/flag).touch()
        r.restore(key,True)
        self.assertFalse((self.home/flag).exists())
        self.assertEqual(self.file.read_text(),'original')

    def test_identical_recovery_point_and_overlay_scope(self):
        key = self.snap(self.name)
        self.assertEqual(self.snap(self.name), key)
        self.file.write_text('changed')
        self.assertNotEqual(self.snap(self.name), key)
        for name in ('.local/lib/cosmic-app-grid/cosmic-overlays',
                     '.local/lib/cosmic-search-light/native.sha256',
                     '.config/cosmic-search-light/frequent-count'):
            self.assertEqual(r.safe(name, r.patterns()), self.home/name)
        with self.assertRaises(ValueError):
            r.safe('.local/state/cosmic-search-light/frequent.json',r.patterns())

    def test_export_only_referenced_originals(self):
        original = 'backup/' + 'a' * 64 + '.desktop'
        folder = h.STATE/'backup'
        folder.mkdir(parents=True)
        (h.STATE/original).write_text('original')
        (folder/('b' * 64 + '.desktop')).write_text('unused')
        (folder/'old-test').write_text('obsolete')
        manager = SimpleNamespace(home=self.home, state=h.STATE, cfg=self.file,
                                  db=h.STATE/'db', apps=self.home/'apps',
                                  data={'owned': {'app': {'backup': original}}},
                                  target=lambda name: self.home/name)
        with tarfile.open(system.backup(manager)) as archive:
            names = [name for name in archive.getnames() if '/backup/' in name]
            self.assertEqual(names, [str((h.STATE/original).relative_to(self.home))])

    def test_preview_older_snapshot_with_retired_switches(self):
        name = '.local/lib/colloid-wifi/launch'
        path = self.home/name
        path.parent.mkdir(parents=True)
        path.write_text('old')
        with patch.object(r,'PATTERNS',r.PATTERNS+[name]):
            key = r.save(dict(files={name:r.describe(path)},packages=h.versions(),
                              triggers={'cosmic-local-build@wifi.path':False,'dam-dwt.timer':False}), '恢复前')
        path.unlink()
        with patch.object(r, 'triggers', return_value={}):
            r.restore(key,apply=True,with_triggers=True)
            self.assertFalse(path.exists())
            bad = r.save(dict(files={},packages=h.versions(),
                              triggers={'cosmic-local-build@wifi.path':True}), '恢复前')
            with self.assertRaises(ValueError):
                r.restore(bad,with_triggers=True)

    def test_restore_skips_old_bennu_override(self):
        name = '.local/bin/bennu'
        path = self.home/name
        path.parent.mkdir(parents=True)
        path.write_text('old launcher')
        with patch.object(r, 'PATTERNS', r.PATTERNS + [name]):
            key = r.save(dict(files={name:r.describe(path)}, packages=h.versions(),
                              triggers={'cosmic-local-build@bennu.path':True}), '恢复前')
        path.unlink()
        with patch.object(r, 'triggers', return_value={}):
            r.restore(key, apply=True, with_triggers=True)
        self.assertFalse(path.exists())

    def test_integrity_and_dedup(self):
        self.snap(self.name)
        key = self.snap(self.name)
        obj, = (r.STORE/'objects').iterdir()
        obj.write_text('tamper')
        self.file.write_text('keep')
        with self.assertRaises(ValueError):
            r.restore(key,True)
        self.assertEqual(self.file.read_text(),'keep')

    def test_reject_traversal_and_links(self):
        for name in ('../outside','/etc/passwd','.config/desktop-appearance-manager/../other',
                     'prefix/.local/bin/cosmic-comp','.ssh/private'):
            with self.assertRaises(ValueError):
                r.safe(name,r.patterns())
        key = self.snap(self.name)
        self.file.unlink()
        self.file.symlink_to(self.home/'outside')
        with self.assertRaises(ValueError):
            r.restore(key,True)
        self.assertFalse((self.home/'outside').exists())

    def test_upgrade_gate(self):
        key = self.snap(self.name)
        self.file.write_text('new')
        self.version.return_value = {'cosmic-comp':'2'}
        with self.assertRaises(ValueError):
            r.restore(key,True)
        r.restore(key,True,config_only=True)
        self.assertEqual(self.file.read_text(),'original')

    def test_unrelated_concurrent_edit_survives(self):
        other = self.file.with_name('z.toml')
        other.write_text('before')
        key = self.snap(self.name,str(other.relative_to(self.home)))
        self.file.write_text('after')
        other.write_text('after')
        copy = r.copy_checked
        def race(src,dst,*args):
            copy(src,dst,*args)
            if dst==self.file:
                other.write_text('external')
        with patch.object(r,'copy_checked',race),self.assertRaises(ValueError):
            r.restore(key,True)
        self.assertEqual(self.file.read_text(),'after')
        self.assertEqual(other.read_text(),'external')

    def test_legacy_snapshot_preserves_stock_launchers(self):
        files = ['.local/bin/cosmic-panel','.local/bin/cosmic-comp','.local/bin/cosmic-files',
                 '.local/lib/cosmic-auto-build/files.json', '.config/systemd/user/dam-dwt.timer',
                 '.config/systemd/user/dam-shortcuts.timer.d/zz-dam-performance.conf',
                 '.config/systemd/user/cosmic-local-build@panel.service.d/auto.conf']
        for name in files:
            path=self.home/name
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(b'legacy')
        key=self.snap(self.name,*files)
        for name in files:
            (self.home/name).unlink()
        self.file.write_text('changed')
        r.restore(key,apply=True)
        self.assertEqual(self.file.read_text(),'original')
        self.assertFalse(any((self.home/name).exists() for name in files))

    def test_old_status_hub_and_patch_archive(self):
        old = '.config/cosmic/io.github.marcelogomes90.cosmic-ext-applet-status-hub/v1/order'
        build = '.local/lib/cosmic-local-build/drag.patch'
        for name in (old,build):
            path = self.home/name
            path.parent.mkdir(parents=True)
            path.write_text('obsolete')
        with patch.object(r,'PATTERNS',r.PATTERNS+[old]):
            key = self.snap(self.name,old,build)
        self.file.write_text('current')
        (self.home/old).unlink()
        (self.home/build).unlink()
        with self.assertRaisesRegex(ValueError,'--config-only'):
            r.restore(key,apply=True)
        self.assertEqual(self.file.read_text(),'current')
        r.restore(key,config_only=True)
        self.assertEqual(self.file.read_text(),'current')
        r.restore(key,config_only=True,apply=True)
        self.assertEqual(self.file.read_text(),'original')
        self.assertFalse((self.home/old).exists())
        self.assertFalse((self.home/build).exists())
        with self.assertRaises(ValueError):
            r.safe(old,r.patterns())

    def test_same_package_snapshot_for_check_and_undo(self):
        key = self.snap(self.name)
        self.file.write_text('current')
        self.version.reset_mock()
        r.restore(key,apply=True)
        self.version.assert_called_once_with()

    def test_upgrade_report_retained(self):
        with patch.object(h.system,'status',return_value={}),patch.object(h,'core',return_value={}):
            h.report()
            self.version.return_value = {'cosmic-comp':'2'}
            h.report()
            p = h.STATE/'reports'
            self.assertEqual(h.read(p/'latest.json')['changes']['cosmic-comp'],['1','2'])
            h.report()
            self.assertEqual(len(list(p.glob('2*.json'))),2)

    def test_trigger_recovery_is_opt_in(self):
        key = r.save(dict(files={},triggers={'dam-scan.path':False},packages=h.versions()),'恢复前')
        with patch.object(r,'triggers',return_value={'dam-scan.path':True}), \
             patch.object(r,'set_triggers') as set_units, patch.object(r.subprocess,'run'):
            r.restore(key,True)
            r.restore(key,False,with_triggers=True)
            set_units.assert_not_called()
            r.restore(key,True,with_triggers=True)
            set_units.assert_called_once_with({'dam-scan.path':False})

    def test_missing_ownership_database(self):
        db = '.local/state/desktop-appearance-manager/inventory.json'
        name = '.local/share/applications/Example.desktop'
        for rel, text in [(db,'{"owned":{"Example":{}}}'),(name,'entry')]:
            path = self.home/rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        key = self.snap(db,name)
        (self.home/db).unlink()
        (self.home/name).unlink()
        r.restore(key,apply=True)
        self.assertEqual((self.home/name).read_text(),'entry')
