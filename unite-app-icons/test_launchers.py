from pathlib import Path
import sys
import json
import tempfile
import unittest
from unittest.mock import patch

from test_icons import SVG, bitmap
from unite import Extension
import launchers

DAM = Path.home()/'.local/lib/desktop-appearance-manager'
if DAM.is_dir():
    sys.path.insert(0, str(DAM))


class AbsoluteIcons(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.h = Path(tmp.name)
        self.base = self.h/'data'
        self.local = self.h/'.local/share'
        self.user = self.local/'applications/sample.desktop'
        self.system = self.base/'applications/sample.desktop'
        self.source = self.h/'应用 程序/app logo.png'
        self.out = self.local/'icons/Colloid/apps/scalable'
        for path in (self.user.parent,self.system.parent,self.source.parent,self.out):
            path.mkdir(parents=True,exist_ok=True)
        (self.out.parents[1]/'index.theme').write_text(
            '[Icon Theme]\nName=Colloid\nDirectories=apps/scalable\n[apps/scalable]\nSize=64\nContext=Applications\nType=Scalable\n')
        self.source.write_bytes(bitmap())
        self.before = ('# header\r\n[Desktop Entry]\r\nType=Application\r\nName=Example\r\n'
                       'Name[zh_CN]=测试\r\nExec=env FOO=bar "/opt/My App/example" --test="a b" %U\r\n'
                       'TryExec=/bin/true\r\nPath=/tmp\r\nIcon='+str(self.source)+'\r\n'
                       'Actions=Private;\r\n\r\n[Desktop Action Private]\r\n'
                       'Name=Private\r\nIcon=/tmp/original.png\r\nExec=/bin/true --private %F\r\n').encode()
        self.system.write_bytes(self.before)
        self.ext = Extension(self.h,[self.local,self.base])

    @patch('unite.refresh_dock')
    def test_launcher_only_update(self, refresh):
        self.ext.run('sync')
        refresh.reset_mock()
        self.ext.run('sync')
        refresh.assert_not_called()
        self.system.write_bytes(self.before.replace(b'--test=',b'--updated='))
        self.ext.run('sync')
        refresh.assert_called_once_with(self.h)

    def test_system_bytes_update_and_uninstall(self):
        self.ext.run('check')
        self.assertFalse(self.user.exists())
        self.ext.run('sync')
        contents = self.user.read_bytes()
        self.assertEqual(launchers.replace(contents,str(self.source)),self.before)
        self.assertEqual(self.system.read_bytes(),self.before)
        name=launchers.field(contents)[1].decode()
        generated=self.out/(name+'.png')
        self.assertTrue(generated.is_file())
        stamp=self.user.stat().st_mtime_ns
        self.ext.run('sync')
        self.assertEqual(self.user.stat().st_mtime_ns, stamp)
        new = self.before.replace(b'--test=',b'--updated=')
        self.system.write_bytes(new)
        self.ext.run('sync')
        self.assertEqual(launchers.replace(self.user.read_bytes(),str(self.source)),new)
        self.system.unlink()
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        self.assertFalse(generated.exists())

    def test_personal_override_escaped_path_and_restore(self):
        self.source=self.source.with_suffix('.svg')
        self.source.write_bytes(SVG)
        before=launchers.replace(self.before,str(self.source).replace(' ',r'\s'))
        self.user.write_bytes(before)
        self.user.chmod(0o750)
        self.ext.run('sync')
        self.assertNotEqual(self.user.read_bytes(),before)
        self.assertTrue(next(self.out.glob('*.svg')).is_file())
        self.assertEqual(self.user.stat().st_mode & 0o777,0o750)
        self.ext.run('sync')
        self.ext.run('disable')
        self.assertEqual(self.user.read_bytes(),before)
        self.assertEqual(self.system.read_bytes(),self.before)

    def test_manual_change_protected(self):
        self.ext.run('sync')
        original=self.user.read_bytes()
        edited = original.replace(b'--test=',b'--manual=')
        self.user.write_bytes(edited)
        self.system.unlink()
        self.ext.run('disable')
        self.assertEqual(self.user.read_bytes(),edited)
        self.assertTrue(next(self.out.glob('*.png')).exists())

    def test_no_shadow_if_correct_or_missing(self):
        self.source.write_bytes(bitmap(64,(4,4,60,60)))
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        self.source.unlink()
        self.ext.run('sync')
        self.assertFalse(self.user.exists())

    def test_update_with_broken_image_never_pins_old_command(self):
        self.ext.run('sync')
        self.source.write_bytes(b'not an image')
        self.system.write_bytes(self.before.replace(b'--test=',b'--updated='))
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        self.assertIn(b'--updated=',self.system.read_bytes())

    def test_local_link_is_not_replaced(self):
        self.user.symlink_to(self.system)
        self.ext.run('sync')
        self.assertTrue(self.user.is_symlink())
        self.assertEqual(self.system.read_bytes(),self.before)

    def test_system_exclusion(self):
        self.ext.run('sync')
        config=self.h/'.config/desktop-appearance-manager/profile.toml'
        config.parent.mkdir(parents=True)
        config.write_text('[automation]\nexclude=["sample"]\n')
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        self.assertFalse(list(self.out.glob('*')))

    def test_native_opt_in_does_not_touch_shared_asset(self):
        src = self.out/'actual.svg'
        src.write_bytes(SVG)
        link = self.out/'brand.svg'
        link.symlink_to(src.name)
        before = launchers.replace(self.before, 'brand')
        self.system.write_bytes(before)
        other = self.system.with_name('other.desktop')
        other.write_bytes(before)
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        rules = self.h/'.config/unite-app-icons/theme-apps.json'
        rules.parent.mkdir(parents=True)
        rules.write_text(json.dumps({'sample':'brand'}))
        self.ext.run('sync')
        alias = launchers.field(self.user.read_bytes())[1].decode()
        self.assertTrue(alias.startswith('unite-app-icons-'))
        self.assertEqual(launchers.replace(self.user.read_bytes(),'brand'), before)
        self.assertEqual(src.read_bytes(),SVG)
        self.assertTrue(link.is_symlink())
        self.assertFalse(self.user.with_name('other.desktop').exists())
        self.ext.run('sync')
        self.assertTrue((self.out/(alias+'.svg')).is_file())
        rules.unlink()
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        self.assertFalse((self.out/(alias+'.svg')).exists())
        self.assertEqual(link.read_bytes(),SVG)

    def test_native_personal_update_and_restore(self):
        src = self.out/'brand.svg'
        src.write_bytes(SVG)
        before = launchers.replace(self.before,'brand')
        self.user.write_bytes(before)
        rules = self.h/'.config/unite-app-icons/theme-apps.json'
        rules.parent.mkdir(parents=True)
        rules.write_text(json.dumps({'sample':'brand'}))
        self.ext.run('sync')
        self.assertNotEqual(self.user.read_bytes(),before)
        src.write_bytes(b'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="4" y="4" width="56" height="56"/></svg>')
        self.ext.run('sync')
        self.assertEqual(self.user.read_bytes(),before)
        self.assertTrue(src.is_file())

    def test_return_to_named(self):
        self.ext.run('sync')
        self.system.write_bytes(launchers.replace(self.before,'native-app'))
        self.ext.run('sync')
        self.assertFalse(self.user.exists())
        self.assertFalse(list(self.out.glob('*')))

    def test_multiple_apps_same_file_name(self):
        other=self.source.parent.parent/'other'/self.source.name
        other.parent.mkdir()
        other.write_bytes(bitmap(color='blue'))
        self.system.with_name('other.desktop').write_bytes(launchers.replace(self.before,str(other)))
        self.ext.run('sync')
        self.assertEqual(len(set(p.read_bytes() for p in self.out.glob('*.png'))),2)

    def test_refuse_ambiguous_entry(self):
        self.system.write_bytes(self.before.replace(b'Icon=',b'Icon=foo\r\nIcon='))
        self.ext.run('sync')
        self.assertFalse(self.user.exists())

    @unittest.skipUnless((DAM/'dam/engine.py').exists(),'requires DAM')
    def test_dam_owns_launch_command(self):
        from dam.engine import Manager
        m = Manager(self.h,[self.system.parent])
        self.system.write_text('[Desktop Entry]\nType=Application\nName=Demo\nExec=electron /opt/foo %U\nIcon='+str(self.source)+'\n')
        m.scan()
        m.change('sample','wayland')
        before = self.user.read_bytes()
        self.assertIn(b'--ozone-platform=wayland',before)
        self.ext.run('sync',m)
        output = self.user.read_bytes()
        self.assertEqual(launchers.field(output)[1],b'sample')
        self.assertEqual(launchers.replace(output,str(self.source)),before)
        self.assertIn(b'data:image/png;base64,',(self.out/'sample.svg').read_bytes())
        m.scan()
        self.assertEqual(self.user.read_bytes(),output)
        self.ext.run('sync',m)
        self.ext.run('disable',m)
        self.assertEqual(self.user.read_bytes(),before)
        m.scan()
        self.assertFalse(m.discover()['sample']['reason'])
