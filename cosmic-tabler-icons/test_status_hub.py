from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image
import status_hub as hub


class StatusHub(unittest.TestCase):
    def test_flatpak_update_with_same_source_and_new_runtime(self):
        import json
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app = root/'app1'
            runtime = root/'runtime1'
            repo = dict(type='git', commit='a'*40,
                        url='https://github.com/marcelogomes90/' + hub.PROGRAM)
            manifest = dict(id=hub.APP, command=hub.PROGRAM,
                            modules=[dict(name=hub.PROGRAM, sources=[repo])])
            for version in ('app1', 'app2'):
                files = root/version/'files'
                files.mkdir(parents=True)
                (files/'manifest.json').write_text(json.dumps(manifest))
            def info(option, ref):
                if option == '--show-runtime':
                    return 'org.freedesktop.Platform/x86_64/25.08'
                return str(app if ref == hub.APP else runtime)
            with patch.object(hub, 'info', side_effect=info):
                first = hub.deployment()
                app = root/'app2'
                second = hub.deployment()
                self.assertEqual(first['commit'], second['commit'])
                self.assertNotEqual(first, second)
                runtime = root/'runtime2'
                self.assertNotEqual(second, hub.deployment())

    def test_unsafe_names_and_input_methods(self):
        for name in ('Fcitx','fcitx5','org.fcitx.Fcitx5','WowType','Rime','../other','/tmp/x','..',''):
            self.assertIsNone(hub.key(name))
        self.assertEqual(hub.key('ChatGPT.desktop'), 'chatgpt')

    def test_skip_unchanged_and_remove_stale_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root/'app.png'
            src.write_bytes(b'first')
            names = {'app':src, 'alias':src}
            with patch.object(hub, 'launchers', return_value=names), patch.object(
                    hub, 'artwork', side_effect=lambda path: path.read_bytes()) as render:
                hub.sync(root)
                hub.sync(root)
                render.assert_called_once()
                icons = root/'launcher-icons'
                custom = icons/'other.png'
                custom.write_bytes(b'custom')
                names.pop('alias')
                src.write_bytes(b'second')
                hub.sync(root)
                self.assertFalse((icons/'alias.png').exists())
                self.assertEqual((icons/'app.png').read_bytes(), b'second')
                hub.remove(root)
                self.assertEqual(list(icons.iterdir()), [custom])

    def test_non_square(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'padded.png'
            image = Image.new('RGBA', (160, 90))
            image.paste('blue', (10, 24, 90, 64))
            image.save(path)
            import io
            result = Image.open(io.BytesIO(hub.artwork(path)))
            box = result.getchannel('A').point(lambda a: 255 if a >= 128 else 0).getbbox()
            self.assertEqual(box, (8, 36, 120, 92))

    def test_installed_tray_aliases(self):
        import shutil
        if not shutil.which('flatpak'):
            self.skipTest('Flatpak unavailable')
        # Validate real launcher aliases when the corresponding apps are installed.
        names = hub.launchers()
        for alias, desktop in [('bilimusic-desktop', 'bilimusic'), ('qing', 'wps-office-prometheus')]:
            if desktop in names:
                self.assertEqual(names[alias], names[desktop])
        self.assertNotIn('fcitx', names)


class Maintenance(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.dest = self.root/'installed'
        self.stage = self.root/'stage'
        self.stage.mkdir()
        self.image = self.stage/hub.PROGRAM
        self.image.write_bytes(b'working')
        self.current = dict(commit='a'*40, app='1', runtime='1', recipe={'patch': '1'})
        self.enterContext(patch.object(hub, 'LIB', self.root))
        self.enterContext(patch.object(hub, 'info', return_value='installed'))
        self.enterContext(patch.object(hub, 'sync'))
        self.enterContext(patch.object(hub, 'deployment', side_effect=lambda: self.current.copy()))
        hub.publish(self.stage, self.dest, self.current)

    def test_only_upstream_root_checkout(self):
        url = 'https://github.com/marcelogomes90/' + hub.PROGRAM
        repo = dict(type='git', commit='1'*40, url=url+'.git')
        deps = dict(type='git', commit='2'*40, url='other', dest='flatpak-cargo/git/dep')
        manifest = dict(id=hub.APP, command=hub.PROGRAM, modules=[
            dict(name=hub.PROGRAM, sources=[deps, repo])])
        self.assertEqual(hub.source(manifest), repo['commit'])
        for change in [dict(url=url+'.example'), dict(commit='main'), dict(dest='vendor')]:
            with patch.dict(repo, change), self.assertRaises(ValueError):
                hub.source(manifest)
        manifest['modules'][0]['sources'].append(repo)
        with self.assertRaises(ValueError):
            hub.source(manifest)

    def test_rebuild_only_when_needed(self):
        with patch.object(hub, 'build') as build:
            hub.maintain(self.dest)
            build.assert_not_called()
            for key in ('runtime', 'app', 'recipe', 'commit'):
                with patch.dict(self.current, {key: 'changed'}):
                    hub.maintain(self.dest)
                    build.assert_called_once_with(self.dest, self.current)
                    build.reset_mock()
            (self.dest/hub.PROGRAM).write_bytes(b'broken')
            self.assertFalse(hub.valid(self.dest))
            hub.maintain(self.dest)
            build.assert_called_once()

    def test_racing_update_and_compiler_failure_keep_old_files_but_reject_launch(self):
        self.current['app'] = '2'
        self.image.write_bytes(b'new')
        with self.assertRaises(ValueError):
            hub.publish(self.stage, self.dest, dict(self.current, app='1'))
        with patch.object(hub.subprocess, 'run', side_effect=RuntimeError('build failed')), self.assertRaises(RuntimeError):
            hub.maintain(self.dest)
        self.assertEqual((self.dest/hub.PROGRAM).read_bytes(), b'working')
        self.assertFalse(hub.valid(self.dest))
        hub.publish(self.stage, self.dest, self.current)
        self.assertTrue(hub.valid(self.dest))
        self.assertEqual((self.dest/hub.PROGRAM).read_bytes(), b'new')

    def test_uninstalled_and_unsupported(self):
        with patch.object(hub, 'build') as build:
            with patch.object(hub, 'info', side_effect=FileNotFoundError):
                hub.maintain(self.dest)
            with patch.object(hub, 'deployment', side_effect=ValueError):
                self.assertFalse(hub.valid(self.dest))
                with self.assertRaises(ValueError):
                    hub.maintain(self.dest)
            build.assert_not_called()

    def test_reload_is_limited_to_managed_instance(self):
        env = [b'COSMIC_PANEL_NAME=Panel', b'FLATPAK_ID='+hub.APP.encode(),
               b'XDG_DATA_HOME='+bytes(Path.home()/'.var/app'/hub.APP/'data/tabler')]
        self.assertTrue(hub.managed(env))
        for i in range(len(env)):
            self.assertFalse(hub.managed(env[:i]+env[i+1:]))
        self.assertFalse(hub.managed([b'COSMIC_PANEL_NAME=Dock', *env[1:]]))
