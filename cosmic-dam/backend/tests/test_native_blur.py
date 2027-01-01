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

    def test_window_controls_are_per_app_and_independent_of_blur(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            apps = root/'.local/share/applications'
            apps.mkdir(parents=True)
            relay = root/blur.BINARY
            relay.parent.mkdir()
            relay.touch(mode=0o755)
            target = apps/'chatgpt.desktop'
            orig = '[Desktop Entry]\nName=ChatGPT\nType=Application\nExec=chatgpt %U\nIcon=test\n'
            target.write_text(orig)
            hub.marker(root,'native-blur',False)
            with mock.patch('dam.hub.Path.home',return_value=root):
                for bad in [('other','3'),('../chatgpt','3'),('chatgpt','4')]:
                    with self.assertRaises(ValueError):
                        hub.main(['controls',*bad])
                hub.main(['controls','chatgpt','3'])
                hub.main(['controls','chatgpt','2'])
                self.assertEqual(blur.controls(root,'chatgpt'),'2')
                self.assertEqual(target.read_text(),orig.replace('Exec=', 'Exec='+blur.prefix(root,'chatgpt')))
                with mock.patch('dam.system.status',return_value={'app-profiles':'已启用'}):
                    row, = hub.apps(root,'chatgpt')
                self.assertIn('窗口装饰',row['desc'])
                options=[a['args'][-1] for a in row['actions'] if a['args'][:2]==('hub','controls')]
                self.assertCountEqual(options,['3','off'])
                hub.main(['controls','chatgpt','off'])
                self.assertEqual(blur.controls(root,'chatgpt'),'off')
                self.assertTrue((root/'.config/blur-app-shell/disable-native').exists())
                self.assertFalse((root/'.config/blur-app-shell/rules.json').exists())
                target.write_text(orig.replace('chatgpt %U','custom-launcher %U'))
                with self.assertRaises(ValueError):
                    hub.main(['controls','chatgpt','3'])
                self.assertIn('custom-launcher',target.read_text())
                marker=root/'.config/blur-app-shell/controls-chatgpt'
                marker.write_text('custom')
                with self.assertRaises(ValueError):
                    hub.main(['controls','chatgpt','off'])
                self.assertEqual(marker.read_text(),'custom')
