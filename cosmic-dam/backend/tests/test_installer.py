"""Run the real installer in a disposable home with no session or system bus."""
import hashlib
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipIf(os.getuid() == 0, 'DAM only supports a regular desktop user')
class Installer(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.units = self.home/'.config/systemd/user'
        self.log = self.home/'commands'
        self.src = self.home/'backend'
        shutil.copytree(ROOT,self.src,ignore=shutil.ignore_patterns('__pycache__','target','.git'))
        self.bin = self.home/'bin'
        self.bin.mkdir()

        def stub(path, body):
            path.write_text('#!/bin/sh\n'+body+'\n')
            path.chmod(0o755)

        stub(self.bin/'systemctl', """
echo "$*" >> "$HOME/commands"
case "$*" in
    *is-enabled*) test "$4" = dam-dwt.timer && test -e "$HOME/old-timer" ;;
esac""")
        stub(self.src/'switch/build', 'touch "$1"')
        stub(self.src/'desktop-appearance-manager', 'exit 0')
        stub(self.bin/'python3', 'case "$*" in *dam.input_memory*) exit 0;; esac\nexec /usr/bin/python3 "$@"')

    def install(self, *args):
        env = dict(HOME=str(self.home), PATH=f'{self.bin}:/usr/bin:/bin',
                   XDG_RUNTIME_DIR=str(self.home), LINUX_CONFIG_TWEAK=str(self.home/'generic'),
                   DBUS_SESSION_BUS_ADDRESS='unix:path=/nonexistent',
                   DBUS_SYSTEM_BUS_ADDRESS='unix:path=/nonexistent')
        self.log.write_text('')
        subprocess.run(['bash','install.sh',*args],cwd=self.src,env=env,check=True)
        return self.log.read_text().splitlines()

    def test_display_guard(self):
        guard = self.home/'.local/lib/desktop-appearance-manager/display-ready'
        units = ['cosmic-app-grid','cosmic-search-light','cosmic-switcher',
                 'dam-window','cosmic-desktop-widgets']
        paths = [self.units/f'{name}.service.d/60-dam-display-ready.conf' for name in units]
        bars = paths[2].with_name('frosted-bars.conf')
        bars.parent.mkdir(parents=True)
        bars.write_text('local')
        for _ in range(2):
            self.assertEqual(self.install('--display-guard'), ['--user daemon-reload'])
            for path in paths:
                self.assertEqual(path.read_text(), '[Service]\nExecCondition=%h/.local/lib/'
                                 'desktop-appearance-manager/display-ready\n')

        def ready(display, code):
            env = dict(XDG_RUNTIME_DIR=str(self.home), WAYLAND_DISPLAY=display)
            self.assertEqual(subprocess.run([guard],env=env,timeout=2).returncode, code)

        name = 'test socket'
        addr = str(self.home/name)
        ready('',1)
        ready(name,1)
        with socket.socket(socket.AF_UNIX) as server:
            server.bind(addr)
            server.listen(1)
            ready(name,0)
            ready(addr,0)
            ready(name,0)  # full backlog must not hang or suppress recovery
        ready(name,1)  # stale socket
        self.assertEqual(self.install('--remove-display-guard'), ['--user daemon-reload'])
        self.assertFalse(guard.exists())
        self.assertFalse(any(path.exists() for path in paths))
        self.assertEqual(bars.read_text(),'local')
        paths[-1].parent.mkdir()
        paths[-1].symlink_to(bars)
        with self.assertRaises(subprocess.CalledProcessError):
            self.install('--display-guard')
        self.assertFalse(guard.exists())
        self.assertFalse(paths[0].exists())
        self.assertEqual(bars.read_text(),'local')

    def test_repeat_install_keeps_paused_jobs_and_migrates_enabled_timer(self):
        first = self.install()
        enabled = ' '.join(line for line in first if ' enable ' in line)
        for unit in ['dam-window.service','dam-scan.path','dam-scan.timer','dam-keyboards.path',
                     'dam-policy@theme.timer','dam-audit@boot.path','cosmic-local-build@clients.timer']:
            self.assertIn(unit, enabled)
        self.assertNotIn('dam-shortcuts.path',enabled)
        self.assertNotIn('dam-caps.path',enabled)
        (self.home/'old-timer').touch()
        custom = self.units/'cosmic-local-build@.path'
        custom.write_text('local')
        profile = self.home/'.config/desktop-appearance-manager/profile.toml'
        profile.write_text('personal')
        again = self.install()
        self.assertEqual(custom.read_text(),'local')
        self.assertEqual(profile.read_text(),'personal')
        self.assertEqual([line for line in again if ' enable ' in line],['--user enable --now dam-dwt.path'])
        self.assertIn('--user disable --now dam-dwt.timer',again)
        self.assertFalse(any(' start ' in line for line in again))
        self.assertEqual(again.count('--user daemon-reload'),1)

    def test_preserves_masks_and_only_upgrades_recognised_regular_files(self):
        self.units.mkdir(parents=True)
        for name in ['dam-window.service','dam-scan.timer','cosmic-local-build@clients.path']:
            (self.units/name).symlink_to('/dev/null')
        script = self.src/'install.sh'
        old = b'old managed wrapper'
        script.write_text(script.read_text().replace(
            '121eb8cceb51f7cf283bf42a14568081685fc032cdc69e02cad1122b06634648',
            hashlib.sha256(old).hexdigest()))
        wrapper = self.home/'.local/bin/cosmic-quickshot'
        wrapper.parent.mkdir(parents=True)
        wrapper.write_bytes(old)
        wrapper.chmod(0o700)
        backup = self.home/'.local/lib/desktop-appearance-manager/helpers/.local/bin/cosmic-quickshot'
        backup.parent.mkdir(parents=True)
        backup.symlink_to(self.home/'missing')
        commands = self.install()
        self.assertEqual(wrapper.read_bytes(),(self.src/'maintenance/scripts/cosmic-quickshot').read_bytes())
        self.assertEqual(wrapper.stat().st_mode & 0o777,0o700)
        self.assertTrue(backup.is_symlink())
        for line in commands:
            if ' enable ' in line or ' start ' in line:
                for name in ['dam-window','dam-scan','cosmic-local-build@clients']:
                    self.assertNotIn(name,line)
        wrapper.write_text('personal')
        self.install()
        self.assertEqual(wrapper.read_text(),'personal')

    def test_hub_install_does_not_manage_units(self):
        self.install()
        self.assertEqual(self.install('--hub-only'),[])

    def test_quickshot_upgrade_preserves_custom_recovery_copy(self):
        directory = self.home/'.local/lib/cosmic-quickshot'
        directory.mkdir(parents=True)
        live = directory/'cosmic-quickshot'
        source = directory/'shot.c'
        saved = self.home/'.local/lib/desktop-appearance-manager/helpers/.local/lib/cosmic-quickshot/cosmic-quickshot'
        saved.parent.mkdir(parents=True)
        script = self.src/'install.sh'
        text = script.read_text()
        for path, digest in [(live,'3a4b327a4d99b46b27ec808b36711a54cdd3c6554d993e1b1fb85fbae9fd4460'),
                             (source,'452ad11f1dddd66aaadcf58175291d8cb697706ffe0d92eba5f58cf7070acf99')]:
            path.write_bytes(path.name.encode())
            text = text.replace(digest,hashlib.sha256(path.read_bytes()).hexdigest())
        script.write_text(text)
        saved.write_bytes(b'personal')
        self.install()
        self.assertEqual(source.read_bytes(),(self.src/'switch/shot.c').read_bytes())
        self.assertEqual(live.read_bytes(),b'')  # stub builder
        self.assertEqual(saved.read_bytes(),b'personal')
