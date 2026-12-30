#!/bin/bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$here/../../cosmic-app-grid"
if [[ ${1:-} != --inside ]]; then
    deps=$PWD/../blur-app-shell/build/deps/usr
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS WAYLAND_SOCKET
    export realhome=$HOME
    mkdir -p build
    session=$(mktemp -d "$PWD"/build/test.XXXXXXXX)
    export HOME="$session"
    echo "$session"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_STATE_HOME="$HOME/.local/state" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
    export GIO_USE_VFS=local GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=COSMIC NO_AT_BRIDGE=1
    export LANG=zh_CN.UTF-8 LANGUAGE=zh_CN
    mkdir -m700 "$XDG_RUNTIME_DIR"
    mkdir -p "$XDG_CONFIG_HOME/cosmic" "$XDG_DATA_HOME"
    cp -r "$realhome"/.config/cosmic/com.system76.CosmicTheme.* "$XDG_CONFIG_HOME/cosmic/"
    export XDG_DATA_DIRS="$realhome/.local/share:/usr/local/share:/usr/share"
    # This session needs a private bus, but no host portal or user services.
    cat > "$HOME/bus.conf" <<'BUS'
<busconfig>
  <type>session</type><listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/>
  </policy>
</busconfig>
BUS
    xvfb-run -a -e /dev/stderr -s '-screen 0 1280x800x24' dbus-run-session --config-file="$HOME/bus.conf" -- bash "$here/render.sh" --inside
    if [[ ${KEEP_TEST_OUTPUT:-0} != 1 ]]; then rm -rf -- "$session"; fi
    exit 0
fi
[[ $HOME == "$PWD"/build/test.* && $XDG_RUNTIME_DIR == "$HOME/run" ]]
export GDK_BACKEND=wayland
mkdir -p "$HOME/.local/lib" "$HOME/.local/bin"
for name in grid light; do
    case $name in
        grid) id=CosmicAppGrid ;;
        light) id=CosmicSearchLight ;;
    esac
    cat > "$HOME/$name" <<END
#!/bin/sh
exec busctl --user call io.github.theonegis.$id /io/github/theonegis/$id org.freedesktop.Application Activate 'a{sv}' 0
END
    chmod 700 "$HOME/$name"
done
config=$XDG_CONFIG_HOME/cosmic/com.system76.CosmicSettings.Shortcuts/v1
mkdir -p "$config"
cat > "$config/custom" <<KEYS
{
    (modifiers: [Super]): Disable,
    (modifiers: [Super], key: "space"): Spawn("$HOME/grid"),
    (modifiers: [Alt], key: "space"): Spawn("$HOME/light"),
}
KEYS
/usr/bin/cosmic-comp --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
apps=()
trap 'kill "${apps[@]}" ${wall:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]] || { tail "$HOME/render.log"; exit 1; }
export WAYLAND_DISPLAY="${socket##*/}"

export GSK_RENDERER=cairo
lib="$here/../build/deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
export LD_LIBRARY_PATH="$lib:$LD_LIBRARY_PATH"
if [[ -z ${BENCH:-} ]]; then
    python3 -B tests/wall.py >"$HOME/wall.log" 2>&1 & wall=$!
fi
for name in grid light; do
    WAYLAND_DEBUG=client "$here/../target/release/cosmic-overlays" "$name" --gapplication-service > "$HOME/$name.log" 2>&1 &
    apps+=("$!")
    echo $! > "$HOME/$name.pid"
done
sleep 2
for bus in io.github.theonegis.CosmicAppGrid io.github.theonegis.CosmicSearchLight; do
    gdbus wait --session --timeout 3 "$bus" || { tail -n 12 "$HOME/"*.log; exit 1; }
done

if [[ -n ${BENCH:-} ]]; then python3 -B "$here/benchmark.py"; exit; fi
python3 -B "$here/run.py"
