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
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/title-font.sh --inside
fi
[[ "$HOME" == "$PWD"/build/session-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
root="$XDG_CONFIG_HOME/cosmic"
mkdir -p "$root"/com.system76.CosmicTheme.{Light,Dark}/v2 "$root/com.system76.CosmicTheme.Mode/v1"
echo false > "$root/com.system76.CosmicTheme.Mode/v1/is_dark"
font() {
    local file="$root/com.system76.CosmicTheme.Light/v2/font"
    printf '(family: "%s", weight: Normal, stretch: Normal, style: Normal,)' "$1" > "$file.new"
    mv "$file.new" "$file"
}
font 'OPPO Sans'
echo "$HOME"
"${TEST_COMP:-build/cosmic-comp}" >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${client:-} "$comp" 2>/dev/null || true' EXIT
sleep 3
display=$(ps -o args= --ppid "$comp" | awk '/Xwayland/ {print $2;exit}')
[[ $display =~ ^:[0-9]+$ ]]
DISPLAY="$display" xmessage -title 'Synology Drive Client' -geometry 620x320 'Font test' & client=$!
sleep 2
for name in before change restore; do
    case "$name" in
        change) font 'DejaVu Serif' ;;
        restore) font 'OPPO Sans' ;;
    esac
    sleep 2
    import -window root "$HOME/$name.png"
    grep -Ei 'OPPOSans|DejaVuSerif' /proc/$comp/maps | awk '{print $NF}' | sort -u
done
python3 - <<'PY'
from PIL import Image, ImageChops
from pathlib import Path
def shot(name):
    return Image.open(Path.home() / (name + '.png')).convert('RGB')
# Ignore minor compositor dithering in the translucent background.
def changes(name):
    diff = ImageChops.difference(shot('before'), shot(name)).convert('L')
    return diff.point(lambda value: 255 if value > 12 else 0).getbbox()
box = changes('change')
print('Changed region', box)
assert box and box[3] - box[1] < 40
assert not changes('restore')
PY
