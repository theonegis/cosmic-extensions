#!/bin/bash
# Stock cosmic-panel, fresh compositor, disposable Fcitx profile, no real user data.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != inner ]]; then
    unset WAYLAND_DISPLAY WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS DISPLAY XAUTHORITY FCITX_ADDON_DIRS
    export HOME="$(mktemp -d /tmp/weather-host-XXXXXXXX)"
    trap 'rm -rf -- "$HOME"' EXIT
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_RUNTIME_DIR="$HOME/run" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland
    xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session -- bash tests/host-ime.sh inner
    exit
fi
[[ "$HOME" == /tmp/weather-host-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
cfg="$XDG_CONFIG_HOME/cosmic"
panel="$cfg/com.system76.CosmicPanel.Panel/v1"
out="$PWD/build/host-ime"
mkdir -p "$panel" "$cfg/com.system76.CosmicPanel/v1" "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME/fcitx5" "$out"
echo '["Panel"]' > "$cfg/com.system76.CosmicPanel/v1/entries"
echo 'Some(["io.github.CosmicWeather"])' > "$panel/plugins_center"
echo 'Some(([],[]))' > "$panel/plugins_wings"
echo '"Panel"' > "$panel/name"
echo 'Top' > "$panel/anchor"
cat > "$XDG_CONFIG_HOME/fcitx5/profile" <<'CFG'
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
CFG
cp data/*.desktop "$XDG_DATA_HOME/applications/"
mkdir -p "$HOME/bin"
printf '#!/bin/bash\nWAYLAND_DEBUG=client exec "%s" "$@" 2>"%s"\n' "${TEST_WEATHER:-$PWD/target/release/cosmic-weather}" "$out/weather.log" > "$HOME/bin/cosmic-weather"
chmod +x "$HOME/bin/cosmic-weather"
export PATH="$HOME/bin:$PATH"
/usr/bin/cosmic-comp --no-xwayland >"$out/comp.log" 2>&1 & comp=$!
trap 'kill ${fc:-} ${p:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}" XDG_CURRENT_DESKTOP=COSMIC
env -u DISPLAY WAYLAND_DEBUG=client /usr/bin/fcitx5 -D --disable=xcb,xim,notifications,notificationitem >"$out/ime.log" 2>&1 & fc=$!
WAYLAND_DEBUG=client "${TEST_PANEL:-/usr/bin/cosmic-panel}" >"$out/panel.log" 2>&1 & p=$!
sleep 6
python3 tests/host-ime.py
grep -q 'get_input_popup_surface' "$out/ime.log"
grep -q 'commit_string("上海")' "$out/ime.log"
grep -q 'commit_string("上海")' "$out/weather.log"
kill -0 "$p"
