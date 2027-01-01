from pathlib import Path
import shutil
import subprocess
import tempfile
from unittest import TestCase, mock

from dam import clients, packages, hub


class ClientTests(TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.local = self.root/'.local'
        self.dest = self.local/'bin/cosmic-weather'
        self.dest.parent.mkdir(parents=True)
        shutil.copy('/usr/bin/true', self.dest)

    def test_glass_is_checked_before_rebuilding_consumers(self):
        for folder in ('cosmic-weather', 'cosmic-tabler-icons', 'cosmic-app-control',
                       'cosmic-status-hub', 'cosmic-desktop-widgets'):
            with self.subTest(folder=folder), mock.patch.object(
                    subprocess, 'check_output', return_value=b' M glass.rs') as status:
                with self.assertRaisesRegex(ValueError, '未提交'):
                    clients.build(self.root/folder, folder, self.local, self.root)
                self.assertIn('cosmic-shell-kit/src/glass.rs', status.call_args.args[0])
                if folder == 'cosmic-desktop-widgets':
                    self.assertIn('cosmic-icon-fix/resolver.rs', status.call_args.args[0])

    def test_healthy_and_uninstalled_not_rebuilt(self):
        (self.dest.parent/'cosmic-app-control').symlink_to(self.dest)
        with mock.patch.object(clients, 'build') as build:
            clients.maintain(self.local, self.root)
            build.assert_not_called()

    def test_tray_gets_icons_and_client_repair(self):
        dest=self.local/'bin/cosmic-status-hub'
        dest.write_bytes(b'broken')
        with mock.patch.object(clients,'build',return_value=Path('/usr/bin/true')), \
             mock.patch('dam.tray_icons.refresh') as refresh:
            clients.maintain(self.local, self.root)
            refresh.assert_called_once_with(self.local)
            self.assertTrue(clients.linked(dest))

    def test_bad_replacement_preserves_original(self):
        self.dest.write_bytes(b'original')
        with mock.patch.object(clients,'build',return_value=self.dest):
            with self.assertRaisesRegex(ValueError,'候选版本'):
                clients.maintain(self.local, self.root)
        self.assertEqual(self.dest.read_bytes(),b'original')

    def test_repair_real_linker_failure(self):
        self.dest.write_bytes(b'broken')
        with mock.patch.object(clients,'build',return_value=Path('/usr/bin/true')):
            clients.maintain(self.local, self.root)
        self.assertTrue(clients.linked(self.dest))

    def test_missing_private_library_requires_matching_hash(self):
        grid = self.local/'lib/cosmic-app-grid'
        light = self.local/'lib/cosmic-search-light'
        grid.mkdir(parents=True)
        light.mkdir()
        exe = grid/'cosmic-overlays'
        lib = light/clients.LAYER
        # A real ELF loader failure with no access to the system installation.
        subprocess.run(['cc','-x','c','-','-shared','-fPIC','-o',lib],check=True,
                       input=b'int answer(void){return 1;}')
        subprocess.run(['cc','-x','c','-','-L',light,'-l:'+clients.LAYER,
                        '-Wl,-rpath,$ORIGIN','-o',exe],check=True,
                       input=b'extern int answer(void); int main(void){return answer();}')
        data = lib.read_bytes()
        (grid/'native.sha256').write_text(f'{exe.name} {clients.digest(exe.read_bytes())}\n'
                                          f'{clients.LAYER} {clients.digest(data)}\n')
        lib.write_bytes(b'wrong version')
        with self.assertRaisesRegex(ValueError,'清单一致'):
            clients.maintain(self.local,self.root)
        self.assertFalse((grid/clients.LAYER).exists())
        lib.write_bytes(data)
        clients.maintain(self.local,self.root)
        self.assertEqual((grid/clients.LAYER).read_bytes(),data)
        self.assertTrue(clients.linked(exe))

    def test_banner_repair_respects_ownership(self):
        kit=self.local/'lib/cosmic-shell-kit'
        project=self.root/'cosmic-shell-kit'
        project.mkdir()
        data=b'#!/bin/sh\nexit 0\n'
        (project/'cosmic-notifications').write_bytes(data)
        target=self.local/'bin/cosmic-notifications'
        clients.session_entry(self.local,project,'cosmic-notifications','banners','cosmic-notifications')
        self.assertFalse(target.exists())
        kit.mkdir(parents=True)
        (kit/'banners').write_text(clients.digest(data))
        clients.session_entry(self.local,project,'cosmic-notifications','banners','cosmic-notifications')
        self.assertEqual(target.read_bytes(),data)
        target.write_bytes(b'custom')
        with self.assertRaisesRegex(ValueError,'保留'):
            clients.session_entry(self.local,project,'cosmic-notifications','banners','cosmic-notifications')
        self.assertEqual(target.read_bytes(),b'custom')

    def test_stock_panel_launcher_and_client(self):
        project=self.root/'cosmic-panel-frost'
        project.mkdir()
        launcher=b'#!/bin/sh'
        (project/'launcher').write_bytes(launcher)
        stamps=self.local/'lib'/project.name
        stamps.mkdir(parents=True)
        (stamps/'launcher').write_text(clients.digest(launcher))
        entry=self.local/'bin/cosmic-panel'
        binary=entry.with_name(project.name)
        binary.write_bytes(b'broken')
        (stamps/'binary').write_text(clients.digest(binary.read_bytes()))
        with mock.patch.object(clients,'build',return_value=Path('/usr/bin/true')):
            clients.maintain(self.local,self.root)
        self.assertEqual(entry.read_bytes(),launcher)
        self.assertEqual((stamps/'binary').read_text(),clients.digest(binary.read_bytes()))
        entry.write_bytes(b'custom')
        with self.assertRaisesRegex(ValueError,'保留'):
            clients.maintain(self.local,self.root)
        self.assertEqual(entry.read_bytes(),b'custom')

    def test_dispatch_and_categories(self):
        versions = {'wps-office':'installed\t1','libgtk-4-1:amd64':'installed\t1'}
        packages.publish(versions,1,self.root)
        versions['wps-office']='installed\t2'
        self.assertEqual(packages.publish(versions,2,self.root),['wps-ui'])
        versions['libgtk-4-1:amd64']='installed\t2'
        self.assertEqual(packages.publish(versions,3,self.root),['clients'])
        self.assertEqual(hub.category('clients'),'auto')
        self.assertEqual(hub.category('wps-ui'),'auto')
