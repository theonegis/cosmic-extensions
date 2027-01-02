#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]];then
    here=$PWD
    session=$(mktemp -d /tmp/dam-button-test-XXXXXX)
    trap 'rm -rf -- "$session"' EXIT
    icons=.local/share/icons/Colloid-Tabler/actions/symbolic
    mkdir -p "$session/$icons" "$session/run"
    cp "$HOME/$icons"/window-{minimize,maximize,restore,close}-symbolic.svg "$session/$icons/"
    chmod 700 "$session/run"
    ../cosmic-dam/backend/switch/build "$session/shot" "$(realpath ../cosmic-dam/backend/switch/shot.c)"
    env -i HOME="$session" PATH="$here/build/deps/usr/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$here/build/deps/usr/lib/x86_64-linux-gnu" \
        XDG_RUNTIME_DIR="$session/run" XDG_CURRENT_DESKTOP=Test GDK_DEBUG=no-portals GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 \
        xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/buttons.sh --inside
    exit
fi
[[ $HOME == /tmp/dam-button-test-* && $XDG_RUNTIME_DIR == "$HOME/run" ]]
export GDK_BACKEND=wayland GIO_USE_VFS=local
dir="$HOME/.config/blur-app-shell"
mkdir -p "$dir"
echo '{"org.example.Foreground":{"enabled":true,"opacity":82,"buttons":{"app_id":"org.example.Foreground","layout":{"pitch":88,"right":44,"center":36}}}}' >"$dir/rules.json"
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
export WAYLAND_DISPLAY=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -S "$WAYLAND_DISPLAY" ]]
python3 tests/window.py Backdrop & bg=$!
sleep .7
"$HOME/shot" --titlebar org.example.Foreground && exit 1 || [[ $? = 3 ]]
DAM_BLUR_TRACE=1 build/native/release/cosmic-native-blur --app org.example.Foreground -- python3 tests/window.py Foreground --buttons --wide 2>"$HOME/trace" & fg=$!
sleep 1.2
cat "$HOME/trace"
kill -0 "$fg"
grep -q 'DAM controls:' "$HOME/trace"
python3 tests/buttons.py
