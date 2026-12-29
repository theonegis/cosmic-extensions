from pathlib import Path
import tempfile
from unittest import TestCase

from PIL import Image

import visual


class VisualComparison(TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.a, self.b, self.diff = [Path(tmp.name)/s for s in ('base','next','diff')]
        self.a.mkdir()
        self.b.mkdir()
        self.image = Image.new('RGB',(256,256),'white')
        self.image.save(self.a/'popup.png')

    def test_local_corner_regression(self):
        self.image.paste((0,0,0),(0,0,3,3))
        self.image.save(self.b/'popup.png')
        error = visual.compare(self.a,self.b,self.diff)
        self.assertEqual(error['popup.png'],{'pixels':9,'bounds':(0,0,3,3)})
        self.assertTrue((self.diff/'popup.png').is_file())

    def test_noise_and_dimensions(self):
        Image.new('RGB',(256,256),(251,254,255)).save(self.b/'popup.png')
        self.assertEqual(visual.compare(self.a,self.b,self.diff),{})
        self.image.resize((255,256)).save(self.b/'popup.png')
        self.assertIn('popup.png',visual.compare(self.a,self.b,self.diff))

    def test_missing_and_unexpected_scenes(self):
        self.image.save(self.b/'other.png')
        self.assertEqual(set(visual.compare(self.a,self.b,self.diff)),{'popup.png','other.png'})
