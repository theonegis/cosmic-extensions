#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    export HOME="$(mktemp -d "$PWD/build/session-XXXXXX")"
    echo "Test images in $HOME"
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
levels=(1 14)
if [[ ${ALL_BLUR_LEVELS:-0} == 1 ]]; then levels=({1..14}); fi
for level in off "${levels[@]}" reset; do
    if [[ $level == off || $level == reset ]]; then
        echo '{}' > "$dir/tmp"
    else
        printf '{"org.example.Foreground":{"enabled":true,"aliases":[],"strength":%s,"opacity":50}}' "$level" > "$dir/tmp"
    fi
    mv "$dir/tmp" "$dir/rules.json"
    sleep 1.5
    import -window root "$HOME/$level.png"
    if [[ $level == 14 ]]; then
        # Change only the backdrop. Keep transient captures out of DAM's PNG set.
        for state in blue restored; do
            kill -USR1 "$bg"
            sleep 1
            import -window root "png:$HOME/$state.tmp"
        done
    fi
done
python3 - "${levels[@]}" <<'PY'
import sys
from pathlib import Path
from PIL import Image, ImageChops, ImageStat
def region(name, x=700):
    return Image.open(Path.home() / f"{name}.png").convert("L").crop((x, 330, x+160, 430))
assert region("off").tobytes() == region("reset").tobytes()
outside = region("off", 320).tobytes()
for level in sys.argv[1:]:
    assert region(level, 320).tobytes() == outside, level
    # White foreground at 50% opacity over black and white stripes.
    assert 186 < ImageStat.Stat(region(level)).mean[0] < 197, level
low, high = (ImageStat.Stat(region(i)).stddev[0] for i in (1, 14))
print("Stripe contrast:", low, high)
assert low > 20 and high < low / 2
def backdrop(name):
    with Image.open(Path.home() / name) as im:
        return im.convert("RGB").crop((700, 330, 860, 430))
# Match DAM's tolerance for variations in the compositor's grain.
delta = ImageChops.difference(backdrop("14.png"), backdrop("restored.tmp"))
assert all(peak <= 6 for _, peak in delta.getextrema()), delta.getextrema()
red, green, blue = ImageStat.Stat(backdrop("blue.tmp")).mean
assert blue > max(red, green) + 30, (red, green, blue)
PY
