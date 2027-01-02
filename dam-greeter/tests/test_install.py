from pathlib import Path
import runpy
import tomllib
import unittest
import tempfile
from unittest.mock import patch
from types import SimpleNamespace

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

    def test_staged_install_preserves_assets(self):
        install=module['install_frontend']
        user=SimpleNamespace(pw_name='owner',pw_uid=1000,pw_dir='/home/owner')
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp)
            for name in ('wallpaper.jpg','start','user','dam-greeter'):
                (base/name).write_bytes(b'original')
                (base/name).chmod(0o755)
            def launch(cmd,**kwargs):
                self.assertEqual(cmd[2], 'owner' if cmd[-1]=='--sync-theme' else 'cosmic-greeter')
                self.assertEqual(cmd[-2].read_bytes(),b'candidate')
                if cmd[-1]=='--sync-theme':
                    cmd[-2].with_name('palette').write_bytes(bytes(7))
            with patch.dict(install.__globals__,BASE=base), patch('os.chown'), patch('pwd.getpwnam',return_value=SimpleNamespace(pw_name='cosmic-greeter',pw_gid=8,pw_dir='/var/lib/cosmic-greeter')), patch('subprocess.run') as run:
                run.side_effect=OSError('preflight failed')
                with self.assertRaises(OSError):
                    install(b'candidate', user)
                self.assertEqual((base/'dam-greeter').read_bytes(),b'original')
                run.side_effect=launch
                install(b'candidate', user)
            self.assertEqual((base/'dam-greeter').read_bytes(),b'candidate')
            self.assertEqual((base/'palette').stat().st_mode & 0o777,0o640)
            for name in ('wallpaper.jpg','start','user'):
                self.assertEqual((base/name).read_bytes(),b'original')

    def test_upgrade_rollback(self):
        upgrade=module['upgrade']
        rollback=module['rollback']
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp)
            current=base/'dam-greeter'
            previous=base/'dam-greeter.previous'
            current.write_bytes(b'gtk')
            current.chmod(0o755)
            for n in ('wallpaper.jpg','user','palette','start'):
                (base/n).write_bytes(b'unchanged')
            def check(path):
                if path.read_bytes()==b'invalid':
                    raise ValueError('failed')
            with patch.dict(upgrade.__globals__,BASE=base,preflight=check):
                with self.assertRaises(ValueError):
                    upgrade(b'invalid')
                self.assertFalse(previous.exists())
                self.assertEqual(current.read_bytes(),b'gtk')
                for binary in (b'cosmic',b'cosmic',b'newer'):
                    upgrade(binary)
                    self.assertEqual(current.read_bytes(),binary)
                    self.assertEqual(previous.read_bytes(),b'gtk')
                rollback()
                self.assertEqual(current.read_bytes(),b'gtk')
                self.assertFalse(previous.exists())
                previous.symlink_to(current)
                with self.assertRaises(ValueError):
                    rollback()
                for n in ('wallpaper.jpg','user','palette','start'):
                    self.assertEqual((base/n).read_bytes(),b'unchanged')

    def test_stock_fallback(self):
        import subprocess
        script=(Path(__file__).resolve().parents[1]/'start').read_text()
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            script=script.replace('/usr/local/lib/dam-greeter',tmp).replace('/usr/bin/cosmic-comp','/bin/false')
            script=script.replace('/usr/bin/cosmic-greeter-start',tmp+'/stock-start').replace('/usr/bin/cosmic-greeter',tmp+'/stock')
            for name in ('stock-start','stock','dam-greeter','start'):
                path=root/name
                path.write_text(script if name=='start' else '#!/bin/sh\n'+('exit 1' if name=='dam-greeter' else 'echo '+name))
                path.chmod(0o755)
            (root/'user').touch()
            (root/'wallpaper.jpg').touch()
            for args,expected in [([],b'stock-start'),(['client'],b'stock')]:
                output=subprocess.check_output([root/'start',*args],stderr=subprocess.PIPE)
                self.assertEqual(output.strip(),expected)
