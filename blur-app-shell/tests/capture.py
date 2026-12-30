"""Wait for the synthetic window in the private Xvfb session before sampling."""
import os
from pathlib import Path
import sys
import time

from PIL import ImageGrab

home = Path.home()
if (home.parent != Path.cwd() / 'build' or not home.name.startswith('session-')
        or os.environ.get('XDG_RUNTIME_DIR') != str(home / 'run')):
    sys.exit('Use the private compositor test runner')
# Software rendering may still be drawing the first frame under build load.
# Sample only after the light test surface appears and motion has stopped.
previous = None
for _ in range(24):
    frame = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
    if min(frame.getpixel((640, 400))[:3]) > 160 and frame == previous:
        frame.save(home / (sys.argv[1] + '.png'), compress_level=1)
        break
    previous = frame
    time.sleep(.15)
else:
    sys.exit('No stable test window for ' + sys.argv[1])
