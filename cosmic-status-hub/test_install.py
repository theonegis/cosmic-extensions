from pathlib import Path
import tempfile
import unittest
from install import ID, FLATPAK, OLD, activate, migrate

class TestTransfer(unittest.TestCase):
    def test_migration(self):
        with tempfile.TemporaryDirectory() as root:
            home=Path(root)
            cosmic=home/'.config/cosmic'
            old=cosmic/FLATPAK/'v1'
            old.mkdir(parents=True)
            (old/'pinned').write_text('[(id:"Fcitx",dup:0)]')
            (old/'order').write_text('[(id:"Fcitx",dup:0),(id:"APP",dup:0)]')
            panel=cosmic/'com.system76.CosmicPanel.Panel/v1'
            panel.mkdir(parents=True)
            text=f'Some(([ "left", ], [ "right", "{OLD[0]}", "last", ]))'
            (panel/'plugins_wings').write_text(text)
            (panel/'plugins_center').write_text('Some(["clock","weather",])')
            migrate(home)
            activate(home)
            cfg=cosmic/ID/'v1'
            self.assertEqual((cfg/'pinned').read_bytes(),(old/'pinned').read_bytes())
            self.assertEqual((cfg/'order').read_bytes(),(old/'order').read_bytes())
            (cfg/'pinned').write_text('[]')
            migrate(home)
            activate(home)
            self.assertEqual((cfg/'pinned').read_text(),'[]')
            self.assertEqual((panel/'plugins_wings').read_text(),text.replace(OLD[0],ID))
            self.assertEqual((panel/'plugins_center').read_text(),'Some(["clock","weather",])')
