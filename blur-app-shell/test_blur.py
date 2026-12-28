import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import blur_app_shell as gui
import install


class Tests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_invalid(self):
        path = self.root / "rules.json"
        path.write_text('{"test":{"enabled":true}}')
        with self.assertRaises(ValueError):
            gui.read_rules(path)

    @unittest.skipUnless(os.environ.get("DISPLAY"), "requires Xvfb or a display")
    def test_settings(self):
        gui.CONFIG = self.root / "rules.json"
        app = gui.Gtk.Application(application_id="org.example.TestBlur",
                                  flags=gui.Gio.ApplicationFlags.NON_UNIQUE)
        app.register()
        window = gui.Settings(app, {})
        first, second = [r for r in window.rows if not r.is_panel][:2]
        window.apps.select_row(first)
        first.switch.set_active(True)
        window.values["strength"][0].set_value(13)
        window.values["opacity"][0].set_value(71)
        window.alias.set_text("Foo， Bar")
        window.cards["玻璃效果"].emit("clicked")
        self.assertEqual(first.rule["strength"], 4)
        window.cards["自定义"].emit("clicked")
        self.assertEqual(first.rule["strength"], 13)
        window.apps.select_row(second)
        self.assertFalse(second.switch.get_active())
        self.assertEqual(window.values["opacity"][0].get_value(), 82)
        persisted = gui.read_rules(gui.CONFIG)[gui.app_id(first.info)]
        self.assertEqual(persisted["aliases"], ["Foo", "Bar"])
        self.assertTrue(persisted["enabled"])
        self.assertEqual(persisted["opacity"], 71)
        window.search.set_text("no-match-123456789")
        window.filter_rows()
        self.assertFalse(window.detail.get_visible())
        window.search.set_text("")
        window.filter_rows()
        self.assertTrue(window.detail.get_visible())
        first.switch.set_active(False)
        self.assertFalse(gui.read_rules(gui.CONFIG)[gui.app_id(first.info)]["enabled"])
        window.destroy()

    @unittest.skipUnless(os.environ.get("DISPLAY"), "requires Xvfb or a display")
    def test_panels(self):
        gui.CONFIG = self.root / "rules.json"
        app = gui.Gtk.Application(application_id="org.example.TestPanels",
                                  flags=gui.Gio.ApplicationFlags.NON_UNIQUE)
        app.register()
        window = gui.Settings(app, {})
        self.addCleanup(window.destroy)
        search, switcher = window.rows[:2]
        self.assertEqual([r.rule["opacity"] for r in (search, switcher)], [82, 88])
        self.assertTrue(search.switch.get_active())
        self.assertFalse(window.alias_box.get_visible())
        window.values["strength"][0].set_value(13)
        window.values["opacity"][0].set_value(68)
        window.search.set_text("切换器")
        window.filter_rows()
        self.assertIs(window.current, switcher)
        window.cards["玻璃效果"].emit("clicked")
        window.cards["自定义"].emit("clicked")
        self.assertEqual(switcher.rule["opacity"], 88)
        window.values["strength"][0].set_value(2)
        window.values["opacity"][0].set_value(92)
        switcher.switch.set_active(False)
        rules = gui.read_rules(gui.CONFIG)
        self.assertEqual((rules["layer:cosmic-search-light"]["strength"],
                          rules["layer:cosmic-search-light"]["opacity"]), (13, 68))
        other = rules["layer:cosmic-switcher"]
        self.assertEqual((other["strength"], other["opacity"], other["enabled"]), (2, 92, False))
        window.search.set_text("super+space")
        window.filter_rows()
        self.assertIs(window.current, search)

    @unittest.skipUnless((install.ROOT / "build/cosmic-comp").exists(), "build first")
    def test_install_restore(self):
        launcher = self.root / ".local/bin/cosmic-comp"
        launcher.parent.mkdir(parents=True)
        original = '#!/bin/sh\nexport XCURSOR_SIZE=24\n' + install.SYSTEM + '\n'
        launcher.write_text(original)
        install.manage(self.root)
        install.manage(self.root)
        self.assertEqual(launcher.read_text().count(install.BLOCK), 1)
        subprocess.run(["sh", "-n", launcher], check=True)
        subprocess.run(["desktop-file-validate", self.root / ".local/share/applications/io.github.BlurAppShell.desktop"], check=True)
        install.manage(self.root, remove=True)
        self.assertEqual(launcher.read_text(), original)
        launcher.unlink()
        install.manage(self.root)
        install.manage(self.root, remove=True)
        self.assertFalse(launcher.exists())


if __name__ == "__main__":
    unittest.main()
