#!/bin/bash
# Test only a nested desktop, with no access to the session bus or real layout.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
if [[ ${1:-} != inside ]]; then
    deps="$PWD/../blur-app-shell/build/deps/usr"
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    tmp=$(mktemp -d /tmp/dam-test-XXXXXXXX)
    trap 'rm -rf -- "$tmp"' EXIT
    export HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CONFIG_HOME="$tmp/.config" XDG_DATA_HOME="$tmp/.local/share"
    export XDG_STATE_HOME="$tmp/.local/state" XDG_CACHE_HOME="$tmp/.cache" GTK_A11Y=none GIO_USE_VFS=local GDK_DEBUG=no-portals
    scale=${DAM_TEST_SCALE:-1}
    [[ $scale == 1 || $scale == 2 ]]
    export GDK_SCALE="$scale" GDK_DPI_SCALE=1 GDK_BACKEND=x11 XDG_CURRENT_DESKTOP=COSMIC GSK_RENDERER=cairo LANG=zh_CN.UTF-8
    unset WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    xvfb-run -a -s "-screen 0 $((1280*scale))x$((860*scale))x24" dbus-run-session -- bash test.sh inside
    exit
fi
[[ $HOME == /tmp/dam-test-* && $HOME == "$XDG_RUNTIME_DIR" && $DISPLAY == :* ]]
panel="$HOME/.config/cosmic/com.system76.CosmicPanel.Panel/v1"
mkdir -p "$HOME/.local/bin" "$panel" "$HOME/.config/desktop-appearance-manager"
cfg="$PWD/backend"
cp "$cfg/shortcuts.ron" "$cfg/profile.toml" "$HOME/.config/desktop-appearance-manager/"
ln -s "$cfg/desktop-appearance-manager" "$HOME/.local/bin/dam"
# Display the full application blur menu without running a real client.
touch "$HOME/.local/bin/cosmic-native-blur"
echo 'Some((["local.cosmic.AppControl"],["local.Tabler.TopbarPower"]))' > "$panel/plugins_wings"
echo 'Some(["local.Tabler.TopbarWeather","local.cosmic.Privacy"])' > "$panel/plugins_center"
"$HOME/.local/bin/dam" maintain-shortcuts
theme="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicTheme"
mkdir -p "$theme.Mode/v1" "$theme.Light/v2" "$theme.Dark/v2"
echo false > "$theme.Mode/v1/is_dark"
echo '(base: "#EE1122FF",)' > "$theme.Light/v2/accent"
echo '(base: "#33EE22FF",)' > "$theme.Dark/v2/accent"
target/release/dam-gui & pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
sleep 1
python3 -B check.py
kill -0 "$pid"
