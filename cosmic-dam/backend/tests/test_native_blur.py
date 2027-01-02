from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase, mock

from dam import native_blur as blur, clients, hub


class NativeBlur(TestCase):
    def test_preserve_data_and_skip_non_native(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            apps = root/'.local/share/applications'
            apps.mkdir(parents=True)
            (root/blur.BINARY).parent.mkdir()
            (root/blur.BINARY).touch()
            config = root/'.config/blur-app-shell/rules.json'
            config.parent.mkdir(parents=True)
            raw = '{"foo":{"enabled":true},"wps-office-wps":{"enabled":true},"flat":{"enabled":true},"layer:bar":{"enabled":true},"../escape":{"enabled":true}}'
            config.write_text(raw)
            orig = '[Desktop Entry]\nType=Application\nName=test\nExec=foo %U\nIcon=custom\n[Desktop Action New]\nExec=foo --new\n'
            target = apps/'foo.desktop'
            target.write_text(orig)
            wps=apps/'wps-office-wps.desktop'
            wps.write_text(orig)
            flat=apps/'flat.desktop'
            flat.write_text(orig.replace('Exec=foo %U','Exec=/usr/bin/flatpak run foo %U'))
            before=flat.read_bytes()
            blur.sync(root)
            snap=target.read_text()
            self.assertEqual(snap.count('--app foo -- '),2)
            self.assertEqual(snap.replace(blur.prefix(root,'foo'),''),orig)
            blur.sync(root)
            self.assertEqual(snap,target.read_text())
            self.assertEqual(flat.read_bytes(),before)
            self.assertEqual(wps.read_text(),orig)
            self.assertEqual(config.read_text(),raw)
            self.assertFalse((apps.parent/'escape.desktop').exists())
            hub.marker(root,'native-blur',False)
            self.assertTrue((config.parent/'disable-native').exists())
            hub.marker(root,'native-blur',True)
            self.assertFalse((config.parent/'disable-native').exists())

    def test_build_does_not_compile_compositor(self):
        with mock.patch('subprocess.check_output',return_value=b''),mock.patch('subprocess.run') as run:
            path=clients.build(Path('blur-app-shell'),'cosmic-native-blur',None,None)
            self.assertEqual(path,Path('blur-app-shell/build/native/release/cosmic-native-blur'))
            self.assertEqual(run.call_args.args[0],('bash','build-native.sh'))

    def test_app_profiles_preserve_existing_blur_launchers(self):
        from dam.policy import Policy
        with TemporaryDirectory() as tmp:
            home = Path(tmp)
            config = home/'.config/desktop-appearance-manager/profile.toml'
            config.parent.mkdir(parents=True)
            config.write_bytes((Path(__file__).resolve().parents[1]/'profile.toml').read_bytes())
            (home/blur.BINARY).parent.mkdir(parents=True)
            (home/blur.BINARY).touch()
            apps = home/'.local/share/applications'
            apps.mkdir(parents=True)
            policy = Policy(home)
            for key in ('chatgpt', 'wemeetapp'):
                with self.subTest(key=key):
                    target = apps/(key+'.desktop')
                    policy.launcher(key)
                    plain = target.read_text()
                    wrapped = blur.wrap(home, key, plain)
                    self.assertIn(blur.prefix(home, key), wrapped)
                    target.write_text(wrapped)
                    policy.launcher(key)
                    self.assertEqual(target.read_text(), wrapped)

    def test_only_selected_button_app_is_wrapped(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            apps = root/'.local/share/applications'
            apps.mkdir(parents=True)
            (root/blur.BINARY).parent.mkdir()
            (root/blur.BINARY).touch()
            cfg = root/'.config/blur-app-shell/rules.json'
            cfg.parent.mkdir(parents=True)
            cfg.write_text('{"A":{"enabled":false,"buttons":{"app_id":"A"}}, "B":{"enabled":true}}')
            entry = '[Desktop Entry]\nType=Application\nName=test\nExec=app %U\n'
            for name in ('A','B'):
                (apps/(name+'.desktop')).write_text(entry)
            blur.sync(root, only='A')
            self.assertIn(blur.prefix(root,'A'), (apps/'A.desktop').read_text())
            self.assertEqual(entry, (apps/'B.desktop').read_text())
            with self.assertRaises(ValueError):
                blur.sync(root, only='Missing')
