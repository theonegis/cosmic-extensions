"""Compare the pristine package and a simulated upstream merge without building."""
from pathlib import Path
import subprocess
import tempfile
import unittest
import maintain as m


class TestSources(unittest.TestCase):
    def test_each_rule_against_distribution(self):
        repo = m.ROOT.parent
        for kind, names in m.PATCHES.items():
            with self.subTest(kind=kind), tempfile.TemporaryDirectory() as tmp:
                package = m.Task(kind).package
                version = subprocess.check_output(
                    ["dpkg-query", "-W", "-f=${source:Version}", package], text=True)
                folder = {"cosmic-panel":"cosmic-panel-ime/build", "cosmic-files":"quicklook",
                          "cosmic-comp":"blur-app-shell/build"}[package]
                archive = repo / folder / f"{package}_{version}.tar.xz"
                if not archive.exists():
                    self.skipTest(f"未缓存本机源包 {archive.name}")
                src = Path(tmp)
                subprocess.run(["tar", "xf", archive, "--strip-components=1", "--exclude=vendor.tar"],
                               cwd=src, check=True)
                patches = [repo / name for name in names]
                if kind == "comp":
                    patches.append(repo / "blur-app-shell/panel-blur.patch")
                for p in patches:
                    self.assertEqual(m.apply_patches(src, [p]), {p.name: "apply"})
                    self.assertEqual(m.apply_patches(src, [p]), {p.name: "upstream"})
