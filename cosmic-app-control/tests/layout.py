from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from install import APP, layout

for original in ('Some(([], []))', 'Some(([\n    "Workspaces",\n], ["Hub", "Power"]))'):
    changed = layout(original)
    assert changed.startswith(f'Some(([\n    "{APP}",')
    assert layout(changed) == changed
    assert layout(changed, remove=True) == original
    assert layout(original, remove=True) == original

for invalid in ('None', f'Some((["Workspaces", "{APP}"], []))'):
    try:
        layout(invalid)
    except ValueError:
        continue
    raise AssertionError(invalid)
