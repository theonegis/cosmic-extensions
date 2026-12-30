import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from frequent import DEFAULT_COUNT, HALF_LIFE, MAX_COUNT, FrequentApps
from search import Result


class FrequentTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.apps = {f'app{i}.desktop': Result(str(i), '应用', None, 'app', i)
                     for i in range(10)}
        self.store = self.reopen()

    def reopen(self):
        return FrequentApps(self.apps, self.home, self.home)

    def test_first_open_and_settings(self):
        store = self.store
        self.assertEqual(store.suggestions(), [])
        pins = self.home / 'cosmic/com.system76.CosmicAppList/v1/favorites'
        pins.parent.mkdir(parents=True)
        pins.write_text('["app3", "app2", "app1", "app0"]')
        self.assertEqual(store.suggestions(), [])
        self.assertFalse(store.history.exists())
        store.record('app8.desktop')
        store.set_count(3)
        items = self.reopen().suggestions()
        self.assertEqual([r.value for r in items], [8])
        self.assertEqual(items[0].source, '常用应用')
        self.assertEqual(self.apps['app8.desktop'].source, '应用')
        store.set_count(0)
        store.record('app2.desktop')
        self.assertEqual(self.reopen().suggestions(), [])
        self.assertNotIn('app2.desktop', store.records())
        store.set_count(1000)
        self.assertEqual(self.reopen().count, MAX_COUNT)

    def test_more_searches_displace_a_top_seven_app(self):
        with patch('frequent.time.time', side_effect=range(100, 111)):
            for i in range(8):
                self.store.record(f'app{i}.desktop')
            self.assertEqual([r.value for r in self.reopen().suggestions()], [7, 6, 5, 4, 3, 2, 1])
            self.store.record('app0.desktop')
            self.assertEqual([r.value for r in self.reopen().suggestions()], [0, 7, 6, 5, 4, 3, 2])

    def test_recency_frequency_and_removal(self):
        store = self.store
        with patch('frequent.time.time', return_value=100):
            store.record('app1.desktop')
            store.record('app1.desktop')
            store.record('app2.desktop')
        with patch('frequent.time.time', return_value=101):
            store.record('app3.desktop')
            self.assertEqual([r.value for r in self.reopen().suggestions()], [1, 3, 2])
        with patch('frequent.time.time', return_value=101 + HALF_LIFE * 2):
            store.record('app2.desktop')
            self.assertEqual(self.reopen().suggestions()[0].value, 2)
        del self.apps['app2.desktop']
        store.record('removed.desktop')
        self.assertEqual([r.value for r in store.suggestions()], [1, 3])
        self.assertEqual(store.history.stat().st_mode & 0o777, 0o600)

    def test_invalid_or_readonly_storage(self):
        store = self.store
        store.history.parent.mkdir()
        for text in ('garbage', '{}', '[]', '{"app1.desktop":[false,"bad"]}'):
            store.history.write_text(text)
            self.assertEqual(store.suggestions(), [])
        for text in ('invalid', '-1', '100000'):
            store.setting.write_text(text)
            self.assertEqual(self.reopen().count, DEFAULT_COUNT)
        with patch('frequent.save', side_effect=PermissionError):
            store.record('app1.desktop')
