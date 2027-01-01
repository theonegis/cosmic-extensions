"""Exercise the shared resolver against the current XDG desktop entries, read-only."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from gi.repository import Gio

home = Path.home()
state = Path(os.environ.get("XDG_STATE_HOME", home / ".local/state"))
manifest = state / "unite-app-icons/manifest.json"
managed = json.loads(manifest.read_text()) if manifest.exists() else {}
entries = {app.get_id().removesuffix(".desktop"): app for app in Gio.AppInfo.get_all()
           if app.should_show() and app.get_id()}
ids = set(entries)
icons = managed.get("icons", {}) if managed.get("enabled") else {}
expected = {app: data["file"] for data in icons.values() for app in data["apps"]}
classes = {}
for app, entry in entries.items():
    wm_class = entry.get_startup_wm_class()
    if wm_class and wm_class != app:
        classes.setdefault(wm_class, set()).add(app)
requested = sorted(ids | expected.keys() | classes.keys())
with tempfile.TemporaryDirectory() as temp:
    source = Path(temp) / "ids"
    source.write_text("\n".join(requested))
    for theme in sys.argv[2:] or ["Colloid-Tabler"]:
        run = subprocess.run([sys.argv[1], "tests::audit", "--ignored", "--nocapture"],
                             env=dict(os.environ, WORKSPACE_ICON_IDS=str(source),
                                      WORKSPACE_ICON_THEME=theme),
                             capture_output=True, text=True, check=True)
        results = {}
        for line in run.stdout.splitlines():
            if line.startswith("ICON\t"):
                _, app, path = line.split("\t", 2)
                results[app] = Path(path)
        assert set(requested) == results.keys(), run.stdout
        failures = [app for app in ids if not results[app].is_file() or
                    results[app].stem in {"application-default", "application-x-executable"}]
        print(f"{theme}: {len(ids)-len(failures)}/{len(ids)} non-default, fallback: {sorted(failures)}")
        # An exact desktop ID wins over an alias even for NoDisplay launchers.
        conflicts = [key for key, apps in classes.items()
                     if not any(results[key].samefile(results[app]) for app in apps)]
        mismatches = [key for key in conflicts if not results[key].is_file() or
                      results[key].stem in {"application-default", "application-x-executable"}]
        print(f"StartupWMClass: {len(classes)-len(mismatches)}/{len(classes)} non-default, "
              f"different icons: {conflicts}")
        wrong = []
        for app, name in expected.items():
            icon = home / ".local/share/icons/Colloid-Light/apps/scalable" / name
            # A themed SVG can supersede Unite's PNG. Match the actual Icon= name
            # against the selected theme first, and the inherited Unite file second.
            entry = entries.get(app)
            alias = entry.get_string("Icon") if entry and hasattr(entry,"get_string") else None
            theme_dir = home / ".local/share/icons" / theme / "apps/scalable"
            themed = [theme_dir / (alias + ext) for ext in (".svg", ".png", ".xpm")] if alias and "/" not in alias else []
            available = [p for p in themed if p.is_file()] or [icon]
            if not any(p.is_file() and p.samefile(results[app]) for p in available):
                wrong.append((app, str(results[app])))
        print(f"Unite: {len(expected)-len(wrong)}/{len(expected)} matched, mismatches: {wrong}")
        for app in ("cloud-drive-ui", "wechat", "qq", "google-chrome", "com.system76.CosmicEdit"):
            if app in results:
                print(app, results[app])
        if failures or wrong or mismatches:
            sys.exit(1)
