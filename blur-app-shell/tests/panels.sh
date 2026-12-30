#!/usr/bin/env bash
# Exercise both real clients against the patched compositor on a private display.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS COSMIC_SEARCH_LIGHT_BLUR
    export TEST_LIGHT=${TEST_LIGHT:-"$HOME/.local/lib/cosmic-search-light/cosmic-overlays"}
    export HOME="$(mktemp -d "$PWD/build/session-XXXXXX")"
    echo "Test images in $HOME"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_STATE_HOME="$HOME/.local/state" GSK_RENDERER=cairo
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test NO_AT_BRIDGE=1 GIO_USE_VFS=local
    mkdir -m700 "$XDG_RUNTIME_DIR"
    if [[ -f /usr/share/vulkan/icd.d/lvp_icd.json ]]; then
        export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    fi
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/panels.sh --inside
fi
[[ $HOME == "$PWD"/build/session-* && $XDG_RUNTIME_DIR == "$HOME/run" ]]
export GDK_BACKEND=wayland
"${TEST_COMP:-build/cosmic-comp}" --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${light:-} ${switcher:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]]
export WAYLAND_DISPLAY="${socket##*/}"
python3 tests/stripes.py & bg=$!
sleep 1
RUST_LOG=cosmic_switcher=debug ../cosmic-switcher/target/release/cosmic-switcher 2>"$HOME/switch.log" & switcher=$!
send() {
    busctl --user --timeout=3 call local.cosmic.Switcher /local/cosmic/Switcher org.freedesktop.DbusActivation ActivateAction 'sasa{sv}' "$1" 0 0
}
# Match the light test card without changing the switcher or the user's theme.
light_config="$HOME/light-config"
mode="$light_config/cosmic/com.system76.CosmicTheme.Mode/v1"
mkdir -p "$mode" "$light_config/gtk-4.0" "$XDG_CONFIG_HOME/blur-app-shell"
echo false > "$mode/is_dark"
printf '[Settings]\ngtk-cursor-blink=false\n' > "$light_config/gtk-4.0/settings.ini"
ln -s "$XDG_CONFIG_HOME/blur-app-shell" "$light_config/blur-app-shell"
for pair in '1 14' '14 1'; do
    read -r a b <<< "$pair"
    # Rust controls and persistence are tested separately in tests/settings.sh.
    cat >"$XDG_CONFIG_HOME/blur-app-shell/rules.json" <<JSON
{"layer:cosmic-search-light":{"enabled":true,"opacity":50,"strength":$a,"aliases":[]},
 "layer:cosmic-switcher":{"enabled":true,"opacity":50,"strength":$b,"aliases":[]}}
JSON
    sleep 0.6
    send mapped
    sleep 3
    import -window root "$HOME/switch-$b.png"
    send cancel
    sleep 0.6
    XDG_CONFIG_HOME="$light_config" "$TEST_LIGHT" light & light=$!
    sleep 2
    import -window root "$HOME/search-$a.png"
    kill "$light"
    wait "$light" || [[ $? == 143 ]]
    unset light
    sleep 0.5
done
python3 - "${SYSTEM_LAYER_STRENGTH:-0}" <<'PY'
import sys
from pathlib import Path
from PIL import Image, ImageStat
for name, area in [('search', (680, 257, 872, 289)), ('switch', (606, 322, 670, 331))]:
    def stats(strength):
        im = Image.open(Path.home() / f'{name}-{strength}.png').convert('L')
        assert ImageStat.Stat(im.crop((94, 258, 250, 289))).stddev[0] > 95
        # Vertical stripes vary horizontally. Measure every row separately so
        # a horizontal selection edge is not mistaken for background contrast.
        x0,y0,x1,y1 = area
        stripes = [ImageStat.Stat(im.crop((x0,y,x1,y+1))).stddev[0] for y in range(y0,y1)]
        return ImageStat.Stat(im.crop(area)), stripes
    _, low_rows = stats(1)
    high, high_rows = stats(14)
    print(name, 'row contrast', min(low_rows), max(high_rows), 'high mean', high.mean[0])
    if sys.argv[1] == "1":
        # Native theme strength is shared by both requests.
        assert max(abs(a-b) for a,b in zip(low_rows, high_rows)) < 3
        assert max(high_rows) < 40
    else:
        assert min(low_rows) > 15 and max(high_rows) < 4
    # Both panel backgrounds should be halfway between the theme base and gray.
    assert (177 < high.mean[0] < 201) if name == 'search' else (62 < high.mean[0] < 93)
PY
