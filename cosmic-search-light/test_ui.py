"""Offscreen tests. No global keys, clipboard or live apps are invoked."""
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from light import Gdk, Gtk, Light, GLib, style


@unittest.skipUnless(Gdk.Display.get_default(), 'needs GTK display')
class OverlayTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        style()

    def setUp(self):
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
        self.assertFalse(ui.body.get_visible())
        self.assertTrue(self.win.get_visible())
        self.key(Gdk.KEY_Escape)
        self.assertFalse(self.win.get_visible())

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
