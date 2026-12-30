"""Check reversible per-user command routing without touching desktop files."""
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

import stock


class StockTest(TestCase):
    def test_modes_and_restore(self):
        with TemporaryDirectory() as tmp:
            home = Path(tmp)
            folder = home / '.local/bin'
            folder.mkdir(parents=True)
            light = folder / 'cosmic-search-light'
            light.touch(mode=0o755)
            self.enterContext(patch.multiple(stock, HOME=home, BIN=folder/'cosmic-app-grid'))
            self.enterContext(patch.object(stock, 'verify'))
            paths = [folder / name for name in ('cosmic-launcher', 'cosmic-app-library')]
            for mode, source in [('install', 'stock-on-demand'), ('exclusive', 'stock-exclusive'),
                                 ('install', 'stock-on-demand')]:
                stock.configure(mode)
                stock.configure('verify')
                for path in paths:
                    self.assertEqual(path.read_bytes(), (stock.ROOT / source).read_bytes())
            stock.configure('restore')
            self.assertFalse(any(path.exists() for path in paths))
            paths[0].write_text('custom')
            with self.assertRaises(ValueError):
                stock.configure('exclusive')
            self.assertEqual(paths[0].read_text(), 'custom')
            self.assertFalse(paths[1].exists())
