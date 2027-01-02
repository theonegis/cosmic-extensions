#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --nested ]]; then exec bash tests/isolate.sh tests/mock.sh; fi
[[ $HOME == /tmp/dam-native-test-* && $XDG_RUNTIME_DIR == "$HOME/run" && $DISPLAY == :* ]]
[[ -z ${WAYLAND_DISPLAY:-} && -z ${WAYLAND_SOCKET:-} ]]
export GDK_BACKEND=wayland GIO_USE_VFS=local GREETD_SOCK="$HOME/mock"
cp build/dam-greeter "$HOME/"
if [[ -f build/wallpaper.jpg ]]; then cp build/wallpaper.jpg "$HOME/";else touch "$HOME/wallpaper.jpg";fi
if [[ ${TEST_THEME:-light} != fallback ]]; then
    theme="$HOME/fixture/cosmic/com.system76.CosmicTheme"
    mkdir -p "$theme.Mode/v1" "$theme.Light/v2" "$theme.Dark/v2"
    echo false > "$theme.Mode/v1/is_dark"
    echo '(base: "#199465FF",)' > "$theme.Light/v2/accent"
    echo '(base: "#F3F3F3FF",)' > "$theme.Light/v2/background"
    echo '(base: "#F6DD6A",)' > "$theme.Dark/v2/accent"
    echo '(base: "#202024FF",)' > "$theme.Dark/v2/background"
    touch "$HOME/palette"
    XDG_CONFIG_HOME="$HOME/fixture" "$HOME/dam-greeter" --sync-theme
    [[ $(od -An -tx1 "$HOME/palette" | tr -d ' ') == 00199465f3f3f3 ]]
    if [[ ${TEST_THEME:-light} == dark ]];then
        echo true > "$theme.Mode/v1/is_dark"
        XDG_CONFIG_HOME="$HOME/fixture" "$HOME/dam-greeter" --sync-theme
        [[ $(od -An -tx1 "$HOME/palette" | tr -d ' ') == 01f6dd6a202024 ]]
    fi
fi
echo 'Luna' >"$HOME/user"
export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
python3 -B tests/mock.py & mock=$!
trap 'kill "$mock" ${comp:-} 2>/dev/null || :' EXIT
for _ in {1..60};do [[ -S "$GREETD_SOCK" ]] && break;sleep .05;done
sed "s|^base=.*|base=$HOME|; s|/usr/bin/cosmic-greeter-start|/bin/false|g; s|/usr/bin/cosmic-greeter|/bin/false|g" start > "$HOME/start"
chmod +x "$HOME/start"
"$HOME/start" >build/test.log 2>&1 & comp=$!
wait "$mock"
timeout 6 tail --pid="$comp" -f /dev/null
wait "$comp"

if grep -E "CRITICAL|panicked" build/test.log; then exit 1; fi
