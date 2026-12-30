"""Offscreen tests. No global keys, clipboard or live apps are invoked."""
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

from frequent import FrequentApps
from search import Result

from light import Gdk, Gtk, Light, GLib, style


@unittest.skipUnless(Gdk.Display.get_default(), 'needs GTK display')
class OverlayTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        style()

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.launchers = [Mock() for _ in range(9)]
        self.apps = {}
        for i, info in enumerate(self.launchers):
            info.get_id.return_value = f'test{i}.desktop'
            self.apps[info.get_id()] = Result(str(i), '应用', 'folder', 'app', info)
        self.store = FrequentApps(self.apps, self.home, self.home)
        for i in reversed(range(7)):
            self.store.record(f'test{i}.desktop')
        self.before = self.store.history.read_bytes()
        self.enterContext(patch('light.FrequentApps', return_value=self.store))
        self.win = Gtk.OffscreenWindow()
        self.ui = Light(self.win, True)
        self.win.show()
        self.addCleanup(self.win.destroy)

    def key(self, key):
        self.ui.key(self.ui.entry, SimpleNamespace(keyval=key, state=0))

    def tick(self, ms):
        loop = GLib.MainLoop()
        GLib.timeout_add(ms, loop.quit)
        loop.run()

    def test_toggle_alt_space(self):
        for mod, visible in ((Gdk.ModifierType.MOD4_MASK, True), (Gdk.ModifierType.MOD1_MASK, False)):
            self.ui.key(self.ui.entry, SimpleNamespace(keyval=Gdk.KEY_space, state=mod))
            self.assertEqual(self.win.get_visible(), visible)

    def test_navigation(self):
        ui = self.ui
        self.key(Gdk.KEY_Tab)
        self.assertEqual(len(ui.items), 5)
        self.key(Gdk.KEY_Down)
        ui.entry.emit('activate')
        self.assertEqual(ui.selected, 'apps')
        ui.entry.set_text('cosmic')
        self.assertIn('COSMIC', ui.items[0].title)
        self.key(Gdk.KEY_Up)
        self.assertEqual(ui.index, len(ui.items) - 1)
        self.key(Gdk.KEY_Escape)
        self.assertTrue(ui.body.get_visible())
        self.assertEqual(len(ui.items), 7)
        self.assertEqual(ui.index, 0)
        self.assertTrue(self.win.get_visible())
        self.key(Gdk.KEY_Escape)
        self.assertFalse(self.win.get_visible())

    def test_click_suggestion_and_resize(self):
        ui = self.ui
        self.tick(80)
        self.assertEqual(len(ui.items), 7)
        self.assertGreaterEqual(ui.scroll.get_allocated_height(), 7 * 54)
        self.assertFalse(ui.options.get_visible())
        self.key(Gdk.KEY_Tab)
        self.assertTrue(ui.options.get_visible())
        ui.less.clicked()
        self.key(Gdk.KEY_Left)
        self.key(Gdk.KEY_Escape)
        self.assertEqual(len(ui.items), 5)
        self.assertEqual(FrequentApps(self.apps, self.home, self.home).count, 5)
        self.assertEqual(self.store.history.read_bytes(), self.before)
        ui.rows.emit('row-activated', ui.rows.get_row_at_index(3))
        self.launchers[3].launch.assert_called_once()
        self.assertFalse(self.win.get_visible())
        self.assertEqual(self.store.history.read_bytes(), self.before)

    def test_empty_apps_prefix_does_not_boost_suggestion(self):
        self.ui.entry.set_text('a ')
        self.key(Gdk.KEY_Down)
        self.ui.entry.emit('activate')
        self.launchers[1].launch.assert_called_once()
        self.assertEqual(self.store.history.read_bytes(), self.before)

    def test_click_search_result_changes_next_ranking(self):
        ui = self.ui
        with patch.object(ui.catalog, 'search', return_value=[self.apps['test5.desktop']]):
            ui.entry.set_text('test')
            ui.rows.emit('row-activated', ui.rows.get_row_at_index(0))
        self.launchers[5].launch.assert_called_once()
        self.assertEqual(FrequentApps(self.apps, self.home, self.home).suggestions()[0].title, '5')

    def test_empty_modes_and_record_search(self):
        ui = self.ui
        for text in ('f ', '=', 'r '):
            ui.entry.set_text(text)
            self.assertFalse(ui.body.get_visible())
        ui.entry.set_text('a ')
        self.assertEqual(len(ui.items), 7)
        with patch.object(ui.catalog, 'search', return_value=[self.apps['test8.desktop']]):
            ui.entry.set_text('a test')
            self.assertEqual(self.store.history.read_bytes(), self.before)
            ui.entry.emit('activate')
        self.assertEqual(self.store.suggestions()[0].title, '8')

    def test_failed_launch_does_not_count(self):
        with patch.object(self.ui.catalog, 'search', return_value=[self.apps['test0.desktop']]):
            self.ui.entry.set_text('a test')
        self.launchers[0].launch.return_value = False
        self.ui.entry.emit('activate')
        self.assertEqual(self.store.history.read_bytes(), self.before)
        self.assertTrue(self.ui.status.get_visible())

    def test_cancel_files_and_ime(self):
        ui = self.ui
        ui.entry.set_text('f *.desktop /usr/share/applications')
        self.tick(400)
        self.assertEqual(ui.items[0].kind, 'file')
        ui.entry.set_text('f *.desktop /usr/share/applications')
        ui.entry.set_text('=6*7')
        self.tick(270)
        self.assertIsNone(ui.job)
        self.assertEqual(ui.items[0].value, '42')
        ui.preedit(ui.entry, '字')
        self.key(Gdk.KEY_Escape)
        self.assertEqual(ui.entry.get_text(), '=6*7')
        ui.preedit(ui.entry, '')
        with patch('light.subprocess.run') as run:
            ui.entry.emit('activate')
            self.assertEqual(run.call_args.args[0], ['wl-copy'])
            self.assertEqual(run.call_args.kwargs['input'], b'42')

    def test_run_explicit_only(self):
        ui = self.ui
        with patch('light.subprocess.Popen') as start:
            ui.entry.set_text('r echo "hello cosmic"')
            self.assertIsNone(ui.timer)
            start.assert_not_called()
            ui.entry.emit('activate')
            self.assertEqual(start.call_args.args[0], ['echo', 'hello cosmic'])

    def test_reopen_cancels_pending_query_and_resets_scope(self):
        ui = self.ui
        ui.selected = 'files'
        ui.entry.set_text('unfinished')
        self.assertIsNotNone(ui.timer)
        ui.preedit(ui.entry, '字')
        ui.reset()
        ui.before_show()
        self.assertEqual(ui.entry.get_text(), '')
        self.assertEqual(ui.selected, 'all')
        self.assertFalse(ui.composing)
        self.assertIsNone(ui.timer)
        self.assertIsNone(ui.job)
        self.assertTrue(ui.suggested)
        self.assertEqual(ui.index, 0)
        self.assertEqual(self.store.history.read_bytes(), self.before)

    def test_reopen_notices_deleted_history(self):
        self.store.history.unlink()
        self.ui.before_show()
        self.assertEqual(self.ui.items, [])
        self.assertFalse(self.ui.body.get_visible())
