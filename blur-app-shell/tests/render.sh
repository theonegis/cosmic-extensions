#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    export HOME="$(mktemp -d "$PWD/build/session-XXXXXX")"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/render.sh --inside
fi
[[ "$HOME" == "$PWD"/build/session-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
python3 -m unittest -v test_blur
export GDK_BACKEND=wayland
dir="$XDG_CONFIG_HOME/blur-app-shell"
mkdir -p "$dir"
"${TEST_COMP:-build/cosmic-comp}" --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
python3 tests/window.py Backdrop & bg=$!
sleep 1
python3 tests/window.py Foreground & fg=$!
for level in off 1 14 reset; do
    if [[ $level == off || $level == reset ]]; then
        echo '{}' > "$dir/tmp"
    else
        printf '{"org.example.Foreground":{"enabled":true,"aliases":[],"strength":%s,"opacity":50}}' "$level" > "$dir/tmp"
    fi
    mv "$dir/tmp" "$dir/rules.json"
    sleep 1.5
    import -window root "$HOME/$level.png"
done
python3 - <<'PY'
from pathlib import Path
from PIL import Image, ImageStat
def region(name, x=700):
    return Image.open(Path.home() / f"{name}.png").convert("L").crop((x, 330, x+160, 430))
assert region("off").tobytes() == region("reset").tobytes()
assert region("off", 320).tobytes() == region("14", 320).tobytes()
low, high = (ImageStat.Stat(region(i)).stddev[0] for i in (1, 14))
print("Stripe contrast:", low, high)
assert low > 20 and high < low / 2
PY
