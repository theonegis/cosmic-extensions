#!/bin/bash
set -eu
cd "$(dirname "$0")"
if [[ ${1:-} != --inner ]]; then
  deps="$PWD/../blur-app-shell/build/deps/usr"
  export PATH="$deps/bin:$PATH" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
  unset DBUS_SESSION_BUS_ADDRESS COSMIC_SESSION_SOCK XDG_ACTIVATION_TOKEN WAYLAND_SOCKET
  export HOME=$(mktemp -d /tmp/peek-test.XXXXXX)
  export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
  export XDG_CURRENT_DESKTOP=COSMIC XDG_SESSION_TYPE=wayland COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 WAYLAND_DISPLAY=wayland-1 GTK_A11Y=none GIO_USE_VFS=local
  mkdir -m700 "$XDG_RUNTIME_DIR"
  echo "$HOME"
  ./install-peek.sh
  if [[ ${1:-} == files* ]]; then ./install-files.sh; fi
  exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash test.sh --inner "${1:-service}"
fi
[[ $HOME == /tmp/peek-test.* && $DISPLAY =~ ^:[0-9]+$ && $XDG_RUNTIME_DIR == "$HOME/run" ]]
env -u WAYLAND_DISPLAY /usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${client:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
xwininfo -root -tree | head -18
export TEST_WIN=$(xwininfo -root -tree | awk '/1280x800|1280x[67]|[Cc][Oo][Ss][Mm][Ii][Cc]/ {print $1;exit}')
mkdir "$HOME/Samples"
file="$HOME/Samples/中文 test #1.pdf"
cp /usr/share/doc/asymptote/CAD.pdf "$file"
uri=$(python3 -c 'from pathlib import Path;import sys;print(Path(sys.argv[1]).as_uri())' "$file")
target=(org.gnome.NautilusPreviewer /org/gnome/NautilusPreviewer org.gnome.NautilusPreviewer2)
visible() { busctl --user get-property "${target[@]}" Visible; }
press() {
python3 - <<'PY'
import ctypes as c
x=c.CDLL('libX11.so.6')
t=c.CDLL('libXtst.so.6')
x.XOpenDisplay.restype=c.c_void_p
d=c.c_void_p(x.XOpenDisplay(None))
assert d
import os,time
x.XSetInputFocus(d,int(os.environ["TEST_WIN"],16),2,0)
x.XSync(d,0)
time.sleep(0.3)
key=x.XKeysymToKeycode(d,32)
for state in (1,0): t.XTestFakeKeyEvent(d,key,state,0)
x.XSync(d,0)
PY
}
if [[ $2 == files* || $2 == native ]]; then
  export PATH="$HOME/.local/bin:$PATH"
  if [[ $2 == native || $2 == files-text ]]; then
    file="$HOME/Samples/notes.txt"
    echo 'Magnetar Peek 文本预览测试' > "$file"
  elif [[ $2 == files-image ]]; then
    file="$HOME/Samples/示例 #1.png"
    cp pkg/usr/share/icons/hicolor/256x256/apps/com.magnetaros.Peek.png "$file"
  elif [[ $2 == files-zip ]]; then
    file="$HOME/Samples/archive.zip"
    python3 -m zipfile -c "$file" "$HOME/Samples/中文 test #1.pdf"
  fi
  cosmic-files --no-daemon "$file" >"$HOME/files.log" 2>&1 & client=$!
  sleep 4
  xwininfo -root -tree | head -14
  import -window root "$HOME/before.png"
  press
else
  busctl --user call "${target[@]}" ShowFile ssbs "$uri" '' true ''
fi
sleep 3
import -window root "$HOME/preview.png"
if [[ $2 == native ]]; then
    if busctl --user list --acquired | grep -q org.gnome.NautilusPreviewer; then exit 1; fi
    python3 - "$HOME" <<'PY2'
import sys
from PIL import Image, ImageChops
a,b=[Image.open(sys.argv[1]+'/'+s+'.png').convert('RGB') for s in ('before','preview')]
assert ImageChops.difference(a,b).getbbox()
PY2
else
    visible | grep 'b true'
fi
press
sleep 2
import -window root "$HOME/after.png"
if [[ $2 != native ]]; then visible | grep 'b false'; fi
