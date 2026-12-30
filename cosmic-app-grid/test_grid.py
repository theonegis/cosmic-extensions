from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch
import install
from grid import geometry, Gdk, Gtk, GLib, Grid, style
from search import Result, Catalog


class GridTests(unittest.TestCase):
    def test_size(self):
        for height in (480, 720, 768, 800, 900, 1080, 1440):
            for count in (0, 1, 6, 10, 11, 50, 180):
                for width in (800, 1024, 1280, 1440, 1920, 2880):
                    w, h, row, icon = geometry(width, height, count)
                    self.assertLessEqual(w, width - 32)
                    if width >= 1280:
                        self.assertEqual(w, 1236)
                    self.assertLessEqual(h, height * .8)
                    self.assertEqual((h-96) % row, 0)
                    self.assertGreaterEqual(row, icon+46)
        self.assertEqual(geometry(1440,900,10)[1], geometry(1440,900,1)[1])
        self.assertGreater(geometry(1440,900,11)[1], geometry(1440,900,10)[1])

    def test_migrate_old_shortcuts(self):
        with TemporaryDirectory() as d:
            home = Path(d)
            profile, custom = home / 'profile', home / 'custom'
            self.enterContext(patch.multiple(install, HOME=home, PROFILE=profile, CUSTOM=custom,
                                              BUTTON=home / 'button'))
            old = f"""{{(modifiers:[Super]):{install.GRID},
                      (modifiers:[Super],key:"space"):{install.LIGHT},
                      (modifiers:[Alt],key:"space"):{install.LIGHT},}}"""
            profile.write_text(old)
            custom.write_text(old.replace('@HOME@', d))
            for path, (_, data, _) in install.updates(False).items():
                entries = install.shortcuts.parse(data.decode())
                expected = install.shortcuts.parse(install.binding(path, install.GRID))
                for key in expected:
                    self.assertEqual(entries[key][0], expected[key][0])
                self.assertIn('cosmic-search-light', str(entries[frozenset(['Alt']), 'space'][0]))
            custom.write_text('{(modifiers:[Super],key:"slash"):Spawn("other"),}')
            with self.assertRaises(ValueError):
                install.updates(False)

    def test_update_restore(self):
        with TemporaryDirectory() as d:
            home = Path(d)
            profile, custom, button = [home / n for n in ('profile','custom','button')]
            text = '{(modifiers:[Super]):Disable,(modifiers:[Super],key:"slash"):Disable,(modifiers:[Super],key:"space"):System(AppLibrary),(modifiers:[Alt],key:"space"):Spawn("light"),}'
            profile.write_text(text)
            custom.write_text(text)
            button.write_text('Name=Applications\nExec=cosmic-app-library\nIcon=view-app-grid\n')
            self.enterContext(patch.multiple(install, HOME=home, PROFILE=profile, CUSTOM=custom,
                                            BUTTON=button, BIN=home/'bin/grid', LIB=home/'lib', STATE=home/'state'))
            install.apply()
            self.assertIn('Spawn("light")', custom.read_text())
            self.assertIn(str(home), custom.read_text())
            self.assertIn('@HOME@', profile.read_text())
            self.assertFalse(install.updates(False))
            install.apply(True)
            self.assertEqual(custom.read_text(), text)
            self.assertEqual(profile.read_text(), text)
            self.assertIn('Exec=cosmic-app-library',button.read_text())
            custom.write_text(text.replace('System(AppLibrary)','Spawn("other")'))
            with self.assertRaises(ValueError):
                install.apply()

    @unittest.skipUnless(Gdk.Display.get_default(), 'GTK display required')
    def test_launch_and_filter(self):
        style()
        win = Gtk.OffscreenWindow()
        win.set_default_size(1280, 800)
        self.addCleanup(win.destroy)
        catalog = Catalog.__new__(Catalog)
        catalog.apps, catalog.applications, catalog.transliterated = [], {}, True
        for i in range(43):
            app = Mock()
            app.get_id.return_value = f'item{i}.desktop'
            item = Result(f'Long title {i:02} for a test application', '应用', 'folder','app',app)
            catalog.applications[app.get_id()] = item
            catalog.apps.append((item, {item.title.lower()}))
        ui = Grid(win, catalog, preview=True)
        win.show()
        def tick():
            loop=GLib.MainLoop()
            GLib.timeout_add(350, loop.quit)
            loop.run()
        tick()
        self.assertEqual(len(ui.buttons),43)
        self.assertIsNone(ui.buttons[0].get_tooltip_text())
        self.assertEqual(ui.buttons[0].get_accessible().get_name(), ui.apps[0].title)
        label=ui.buttons[0].get_child().get_children()[1]
        self.assertTrue(label.get_layout().is_ellipsized())
        self.assertEqual(label.get_layout().get_line_count(),1)
        ui.entry.set_text('long')
        tick()
        self.assertEqual(len(ui.buttons),43)
        ui.entry.set_text('notfound')
        tick()
        self.assertFalse(ui.buttons)
        ui.entry.set_text('title 17')
        tick()
        self.assertEqual(len(ui.buttons),1)
        self.assertEqual(ui.buttons[0].get_allocated_width(),120)
        ui.buttons[0].clicked()
        ui.apps[17].value.launch.assert_called_once()
        self.assertFalse(win.get_visible())

    @unittest.skipUnless(Gdk.Display.get_default(), 'GTK display required')
    def test_reopen_keeps_catalog_and_resets_selection(self):
        win = Gtk.OffscreenWindow()
        self.addCleanup(win.destroy)
        ui = Grid(win, preview=True)
        catalog = ui.catalog
        ui.prepare(Mock(width=1280, height=800), 1)
        ui.entry.set_text('不存在的应用')
        ui.preedit(ui.entry, '字')
        ui.reset()
        ui.before_show()
        self.assertIs(ui.catalog, catalog)
        self.assertEqual(ui.entry.get_text(), '')
        self.assertEqual(ui.index, -1)
        self.assertFalse(ui.composing)
        self.assertFalse(ui.pending)
        self.assertEqual(len(ui.buttons), len(ui.apps))
