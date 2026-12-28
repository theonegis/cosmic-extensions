"""Exercise the configured F17 shortcut with no Wayland Alt mask, on a private bus."""
import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

if sys.argv[1:2] != ['--private']:
    os.execvp('dbus-run-session', ['dbus-run-session', '--', sys.executable,
              __file__, '--private', *sys.argv[1:]])

binary = Path(sys.argv[2]).resolve()
data = Path(sys.argv[3]).resolve()
picker = data / 'dam-window-picker'
bindings = (data / 'dam-alt.ron').read_text()
def run_alias(key, mods=''):
    match = re.search(r'\[' + mods + r'\], key: "' + key + r'".*dam-window-picker ([\w-]+)"', bindings)
    assert match, f'Missing alias {mods} {key}'
    subprocess.run([picker, match[1]],check=True)

server = subprocess.Popen([binary], env=dict(os.environ, RUST_LOG='cosmic_switcher=debug'),
                          stderr=subprocess.PIPE, text=True)
ready, preview, dismissed, moved = [threading.Event() for _ in range(4)]
def monitor():
    for line in server.stderr:
        if 'Ready with' in line:
            ready.set()
        if 'Received preview' in line:
            preview.set()
        if 'Dismissed Windows' in line:
            dismissed.set()
        if 'Selected index 0' in line:
            moved.set()

threading.Thread(target=monitor,daemon=True).start()
try:
    assert ready.wait(5)
    start=time.monotonic()
    run_alias('XF86Launch8')
    assert preview.wait(2), 'no captured frame'
    assert not dismissed.wait(1), f'premature Alt confirmation after {time.monotonic()-start:.3f}s'
    run_alias('XF86Launch8','Alt, Shift')
    assert moved.wait(1), 'reverse Tab must advance the same session'
    subprocess.run([picker,'commit'],check=True)
    assert not dismissed.wait(1), 'Super release must not confirm Alt'
    run_alias('XF86Launch6')
    assert dismissed.wait(1), 'Alt release must confirm'
    print('PASS: no premature switch for 2s, reverse, independent Super/Alt release')
finally:
    server.terminate()
    server.wait(timeout=3)
