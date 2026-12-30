#!/usr/bin/env bash
# Exercise the production GTK 4 UI in isolation.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GIO_USE_VFS=local GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=COSMIC
    export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
    mkdir -p build
    export HOME="$(mktemp -d "$PWD/build/ui-session-XXXXXX")"
    echo "Test images in $HOME"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/settings.sh --inside
fi
[[ "$HOME" == "$PWD"/build/ui-session-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
./build-settings.sh --test
python3 -B -m unittest -v test_blur
./build/ui-target/release/blur-app-shell --list | sed -n '1,2p'
