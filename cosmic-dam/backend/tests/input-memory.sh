#!/bin/bash
# Never use the user's input session, settings, tray or compositor.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
if [[ ${1:-} != --inside ]]; then
    if [[ ${1:-} == --swipe ]]; then
        MODULE=--swipe
    else
        MODULE=$(realpath "${1:?pass libcosmicmemory.so}")
    fi
    export MODULE
    deps="$PWD/../../blur-app-shell/build/deps/usr"
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS LD_PRELOAD FCITX_ADDON_DIRS
    scratch=$(mktemp -d /tmp/dam-ic-XXXXXXXX)
    export HOME="$scratch"
    trap 'rm -rf -- "$scratch"' EXIT
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    export GTK_A11Y=none GDK_DEBUG=no-portals GIO_USE_VFS=local XDG_CURRENT_DESKTOP=COSMIC GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    mkdir -m700 "$XDG_RUNTIME_DIR"
    xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/input-memory.sh --inside
    exit
fi
[[ $HOME == /tmp/dam-ic-* && $XDG_RUNTIME_DIR == "$HOME/run" && $DISPLAY == :* ]]
cosmic-comp --no-xwayland > "$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${a:-} ${b:-} ${c:-} ${im:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY=${socket##*/} GDK_BACKEND=wayland GTK_IM_MODULE=wayland
xdisplay=$DISPLAY
unset DISPLAY
export DAM_TEST_DESKTOP=1
./switch/build "$HOME/workspace" "$PWD/tests/workspace/shot.c"
if [[ $MODULE == --swipe ]]; then
    ./switch/build "$HOME/window"
    python3 -B tests/memory-window.py Video --fullscreen & a=$!
    sleep 1
    "$HOME/window" & c=$!
    sleep .5
    "$HOME/workspace" empty
    sleep .6
    swipe(){
        kill -s RTMIN+2 "$c"
        sleep .5
        local counts
        counts=$("$HOME/workspace" counts)
        echo "$1 (activated, minimized here, minimized elsewhere): $counts"
        [[ $counts == "$2" ]]
    }
    swipe empty "1 0 0"
    python3 -B tests/memory-window.py Editor & b=$!
    sleep 1
    [[ $("$HOME/workspace" counts) == "2 0 0" ]]
    swipe editor "1 1 0"
    swipe repeated "1 1 0"
    exit
fi
trap 'tail -38 "$HOME/im.log" || true' ERR
mkdir -p "$XDG_DATA_HOME/fcitx5/addon" "$XDG_CONFIG_HOME/fcitx5"
sed "s|@LIBRARY@|${MODULE%.so}|" maintenance/scripts/cosmic-input-memory/cosmicmemory.conf > "$XDG_DATA_HOME/fcitx5/addon/cosmicmemory.conf"
cat > "$XDG_CONFIG_HOME/fcitx5/profile" <<'EOF'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=wowtype
[Groups/0/Items/0]
Name=keyboard-us
[Groups/0/Items/1]
Name=wowtype
[GroupOrder]
0=Default
EOF
printf '[Hotkey/TriggerKeys]\n0=Control+space\n\n[Behavior]\nShareInputState=Program\nActiveByDefault=False\n' > "$XDG_CONFIG_HOME/fcitx5/config"
descriptor="$XDG_DATA_HOME/fcitx5/addon/cosmicmemory.conf"
if [[ ${HOT:-0} == 1 ]]; then mv "$descriptor" "$HOME/pending"; fi
controller(){ busctl --user --auto-start=no call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 "$@"; }
fcitx5 -D --disable=notificationitem >"$HOME/im.log" 2>&1 & im=$!
sleep 1
grep -E "cosmicmemory|wayland|wowtype" "$HOME/im.log" || true
if [[ ${HOT:-0} != 1 ]]; then grep -q libcosmicmemory "/proc/$im/maps"; fi
check(){
    sleep .35
    local current
    current=$(fcitx5-remote -n)
    echo "$2: $current (expected $1)"
    if [[ "$current" != "$1" ]]; then
        busctl --user call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 DebugInfo
        return 1
    fi
}
python3 -B tests/memory-window.py First & a=$!
sleep 1
kill -USR1 "$a"
check keyboard-us first
fcitx5-remote -s wowtype
check wowtype switched
if [[ ${HOT:-0} == 1 ]]; then
    mv "$HOME/pending" "$descriptor"
    controller Refresh
    sleep .35
    grep -q libcosmicmemory "/proc/$im/maps"
    check wowtype hot-load
fi
status(){
    local s
    s=$(controller GetConfig s fcitx://config/addon/cosmicmemory)
    echo "cosmicmemory $s"
    [[ $s == *'"Ready" s "True"'* && $s == *'"Enabled" s "'$1'"'* ]]
}
status True
python3 -B tests/memory-window.py Second & b=$!
sleep 1.2
kill -USR1 "$b"
check keyboard-us late-focus
kill "$b"; unset b
check wowtype restored
kill -USR2 "$a"; sleep .6; kill -USR1 "$a"
check wowtype refocus
python3 -B tests/memory-window.py First & c=$!
sleep 1
kill -USR1 "$c"
check wowtype shared
kill "$a" "$c"; unset a c
sleep .5
python3 -B tests/memory-window.py First & a=$!
sleep 1
kill -USR1 "$a"
check keyboard-us reopened
# Exercise the actual accelerator, with neither the tray nor a D-Bus IM switch.
[[ $xdisplay == :* ]]
DISPLAY="$xdisplay" python3 -B - <<'KEY'
from ctypes import CDLL, c_void_p
x=CDLL('libX11.so.6')
t=CDLL('libXtst.so.6')
x.XOpenDisplay.restype=c_void_p
d=c_void_p(x.XOpenDisplay(None))
assert d
import re, subprocess, time
tree=subprocess.check_output(["xwininfo","-root","-tree"],text=True)
wid=int(re.search(r'(0x[0-9a-f]+).*1280x800',tree)[1],16)
x.XSetInputFocus(d,wid,1,0)
x.XSync(d,0)
time.sleep(.25)
for sym,down in [(0xffe3,1),(32,1),(32,0),(0xffe3,0)]:
    t.XTestFakeKeyEvent(d,x.XKeysymToKeycode(d,sym),down,0)
    x.XSync(d,0)
    time.sleep(.06)
KEY
check wowtype accelerator
python3 -B tests/memory-window.py Second & b=$!
sleep 1; kill -USR1 "$b"
check keyboard-us after-accelerator
kill "$b"; unset b
check wowtype accelerator-restore
# A deliberate return to English must replace the previously saved choice.
fcitx5-remote -s keyboard-us
check keyboard-us manual-english
python3 -B tests/memory-window.py Second & b=$!
sleep 1; kill -USR1 "$b"
check keyboard-us second-reopened
fcitx5-remote -s wowtype
check wowtype second-chinese
kill "$b"; unset b
check keyboard-us restore-english
pause="$XDG_CONFIG_HOME/fcitx5/conf/cosmicmemory.conf"
mkdir -p "$(dirname "$pause")"
python3 -B -m dam disable memory
grep -q "^Enabled=False" "$pause"
status False
fcitx5-remote -s wowtype
check wowtype paused
kill -USR2 "$a"; sleep .5; kill -USR1 "$a"
check wowtype paused-refocus
python3 -B -m dam enable memory
grep -q "^Enabled=True" "$pause"
status True
check keyboard-us resumed
# Two different applications, one still activated in fullscreen on the
# hidden workspace. Returning to it need not generate a new activated event.
kill "$a"; unset a
sleep .5
python3 -B tests/memory-window.py Video --fullscreen & a=$!
sleep 1; kill -USR1 "$a"
check keyboard-us video-first
fcitx5-remote -s wowtype
check wowtype video-chinese
"$HOME/workspace" empty
sleep .6
python3 -B tests/memory-window.py Editor & b=$!
sleep 1; kill -USR1 "$b"
check keyboard-us editor-first
[[ $("$HOME/workspace" counts) == "2 0 0" ]]
"$HOME/workspace" occupied
sleep .6
check wowtype video-return
"$HOME/workspace" occupied
sleep .6
check keyboard-us editor-return
fcitx5-remote -e
wait "$im"
unset im
