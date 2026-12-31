import unittest
from maintain import layout,PLUGIN

class LayoutTests(unittest.TestCase):
    def test_after_weather(self):
        for app in ('io.github.CosmicWeather','local.Tabler.TopbarWeather'):
            source=f'Some(["clock", "{app}", "keep"])'
            updated=layout(source)
            self.assertEqual(updated.split('"')[1::2],['clock',app,PLUGIN,'keep'])
            self.assertEqual(layout(updated),updated)
            self.assertEqual(layout(updated,True).split('"')[1::2],['clock',app,'keep'])
    def test_ambiguous(self):
        for text in ['Some(["clock"])','None','Some(["io.github.CosmicWeather","local.Tabler.TopbarWeather"])']:
            with self.assertRaises(ValueError):
                layout(text)
