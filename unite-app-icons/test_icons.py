import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image
from normalize import geometry, normalize, vector_alpha
from unite import Extension

SVG = b'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="10 20 100 100">
<defs><linearGradient id="ink"><stop stop-color="#212121"/></linearGradient></defs>
<path d="M20 40h60v30H20z" fill="url(#ink)"/></svg>'''


def bitmap(size=128, bounds=(0,0,128,128), color='red'):
    img = Image.new('RGBA', (size, size))
    img.paste(color, bounds)
    buf = io.BytesIO()
    img.save(buf, 'PNG')
    return buf.getvalue()


def bounds(alpha):
    return alpha.point(lambda a: 255 if a>=128 else 0).getbbox()


class Graphics(unittest.TestCase):
    def test_svg_keeps_paths_gradient_and_aspect(self):
        new = normalize(SVG, True)
        self.assertIn(b'<path',new)
        self.assertIn(b'url(#ink)',new)
        self.assertNotIn(b'<image',new)
        for actual, target in zip(bounds(vector_alpha(new)), (32,144,480,368)):
            self.assertAlmostEqual(actual, target, delta=1)  # fractional SVG edges
        self.assertFalse(normalize(new, True))

    def test_vector_without_viewbox(self):
        xml=b'<svg xmlns="http://www.w3.org/2000/svg" width="84" height="42"><rect width="84" height="42"/></svg>'
        self.assertEqual(bounds(vector_alpha(normalize(xml,True))), (32,144,480,368))

    def test_non_square_padded_bitmap(self):
        result = normalize(bitmap(128,(12,4,36,52)),False)
        a=Image.open(io.BytesIO(result)).getchannel('A')
        self.assertEqual(bounds(a), (144,32,368,480))
        self.assertFalse(normalize(result,False))

    def test_already_correct_and_shadow(self):
        im=Image.new('L',(64,64),32)
        im.paste(255,(4,4,60,60))
        self.assertIsNone(geometry(im))
        self.assertFalse(normalize(bitmap(64,(4,4,60,60)),False))

    def test_reject_external_and_empty(self):
        for payload in (b'<script/>',b'<image href="file:///tmp/img.png"/>',
                        b'<use href="https://invalid.example/a.svg"/>',b'<style>@import "ref.css";</style>'):
            with self.assertRaises(ValueError):
                normalize(SVG.replace(b'</svg>',payload+b'</svg>'),True)
        with self.assertRaises(ValueError):
            normalize(bitmap(128,(0,0,0,0)),False)


class Workflow(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.h=Path(tmp.name)
        root=self.h/'data'
        self.apps=root/'applications'
        self.apps.mkdir(parents=True)
        self.src=root/'icons/hicolor/scalable/apps'
        self.src.mkdir(parents=True)
        self.out=self.h/'.local/share/icons/Colloid/apps/scalable'
        self.out.mkdir(parents=True)
        (self.out.parents[1]/'index.theme').write_text(
            '[Icon Theme]\nName=Colloid\nDirectories=apps/scalable\n[apps/scalable]\nSize=64\nContext=Applications\nType=Scalable\n')
        self.ext=Extension(self.h,[root])
        self.desktop=self.apps/'test.desktop'
        self.desktop.write_text('[Desktop Entry]\nType=Application\nName=Test\nIcon=test\nExec=/bin/false\n')
        self.original=self.src/'test.svg'
        self.original.write_bytes(SVG)
        self.output=self.out/'test.svg'

    @patch('unite.refresh_dock')
    def test_tabler_child_keeps_parent_assets(self, refresh):
        profile = self.h/'.config/desktop-appearance-manager/profile.toml'
        profile.parent.mkdir(parents=True, exist_ok=True)
        profile.write_text('[appearance]\nicons="Colloid-Tabler"\n')
        self.ext.run('sync')
        self.assertTrue(self.output.is_file())
        self.assertFalse((self.h/'.local/share/icons/Colloid-Tabler').exists())

    @patch('unite.refresh_dock')
    def test_refresh_after_batch_only(self, refresh):
        (self.apps/'other.desktop').write_text(self.desktop.read_text().replace('Icon=test','Icon=other'))
        (self.src/'other.svg').write_bytes(SVG)
        self.ext.run('check')
        refresh.assert_not_called()
        self.ext.run('sync')
        refresh.assert_called_once_with(self.h)
        self.ext.run('sync')
        refresh.assert_called_once_with(self.h)
        self.ext.run('disable')
        self.assertEqual(refresh.call_count, 2)

    @patch('unite.refresh_dock')
    def test_refresh_waits_for_cache_retry(self, refresh):
        with patch('unite.subprocess.run', side_effect=OSError('cache failed')), patch('unite.render',return_value=SVG):
            with self.assertRaises(OSError):
                self.ext.run('sync')
        refresh.assert_not_called()
        self.ext.run('sync')
        refresh.assert_called_once_with(self.h)

    def test_sync_updates_remove_and_cache(self):
        self.ext.run('check')
        self.assertFalse(self.output.exists())
        self.ext.run('sync')
        self.assertTrue((self.out.parents[1]/'icon-theme.cache').is_file())
        first=self.output.read_bytes()
        stamp=self.output.stat().st_mtime_ns
        with patch('unite.render',side_effect=AssertionError):
            self.ext.run('sync')
        self.assertEqual(self.output.stat().st_mtime_ns,stamp)
        self.original.write_bytes(SVG.replace(b'#212121',b'#111111'))
        self.ext.run('sync')
        self.assertNotEqual(first,self.output.read_bytes())
        self.desktop.unlink()
        self.ext.run('sync')
        self.assertFalse(self.output.exists())

    def test_skips_existing_and_changed(self):
        self.output.write_bytes(b'existing')
        self.ext.run('sync')
        self.assertEqual(self.output.read_bytes(),b'existing')
        self.output.unlink()
        self.ext.run('sync')
        self.output.write_bytes(b'personal')
        self.ext.run('sync')
        self.ext.run('disable')
        self.assertEqual(self.output.read_bytes(),b'personal')

    def test_shared_and_format_change(self):
        shared=self.apps/'other.desktop'
        shared.write_bytes(self.desktop.read_bytes())
        self.ext.run('sync')
        self.desktop.unlink()
        self.ext.run('sync')
        self.assertTrue(self.output.exists())
        self.original.unlink()
        self.original.with_suffix('.png').write_bytes(bitmap())
        self.ext.run('sync')
        self.assertFalse(self.output.exists())
        self.assertTrue(self.output.with_suffix('.png').exists())
        self.ext.run('disable')
        self.ext.run('sync')
        self.assertFalse(self.output.with_suffix('.png').exists())
        self.ext.run('enable')
        self.assertTrue(self.output.with_suffix('.png').exists())

    def test_skip_hidden_and_manual_links(self):
        self.desktop.write_text(self.desktop.read_text()+'NoDisplay=true\n')
        self.ext.run('sync')
        self.assertFalse(self.output.exists())
        self.desktop.write_text(self.desktop.read_text().replace('true','false'))
        self.output.symlink_to(self.h/'missing')
        self.ext.run('sync')
        self.assertTrue(self.output.is_symlink())
        self.assertFalse((self.h/'missing').exists())

    def test_failure_isolated(self):
        self.original.write_bytes(b'wrong')
        (self.src/'working.png').write_bytes(bitmap())
        (self.apps/'second.desktop').write_text(self.desktop.read_text().replace('Icon=test','Icon=working'))
        self.ext.run('sync')
        self.assertEqual(list(json.loads(self.ext.db.read_text())['icons']),['working'])


if __name__=='__main__':
    unittest.main()
