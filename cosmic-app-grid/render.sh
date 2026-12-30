#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ ${1:-} != --inside ]]; then
    deps=$(realpath ../blur-app-shell/build/deps/usr)
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS WAYLAND_SOCKET
    realhome=$HOME
    mkdir -p build
    export HOME=$(mktemp -d "$PWD"/build/test.XXXXXXXX)
    echo "$HOME"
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
    exec xvfb-run -a -e /dev/stderr -s '-screen 0 1280x800x24' dbus-run-session --config-file="$HOME/bus.conf" -- bash render.sh --inside
fi
[[ $HOME == "$PWD"/build/test.* && $XDG_RUNTIME_DIR == "$HOME/run" ]]
export GDK_BACKEND=wayland
capture() {
    python3 -B -c 'from PIL import ImageGrab
import os,sys
ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(sys.argv[1], compress_level=1)' "$1"
}
# Use the same fast activation path as the two installed launchers.
python3 -B - <<'PYTEST'
from pathlib import Path
import sys
sys.path.insert(0, '../cosmic-search-light')
from service import Service
for name, script, app_id in [('cosmic-app-grid', 'grid.py', 'CosmicAppGrid'),
                              ('cosmic-search-light', 'light.py', 'CosmicSearchLight')]:
    path = Path.home() / name
    path.write_bytes(Service(name, script, 'io.github.theonegis.' + app_id).wrapper)
    path.chmod(0o700)
PYTEST
config=$XDG_CONFIG_HOME/cosmic/com.system76.CosmicSettings.Shortcuts/v1
mkdir -p "$config"
cat > "$config/custom" <<KEYS
{
    (modifiers: [Super]): Disable,
    (modifiers: [Super], key: "slash"): Disable,
    (modifiers: [Super], key: "space"): Spawn("$HOME/cosmic-app-grid"),
    (modifiers: [Alt], key: "space"): Spawn("$HOME/cosmic-search-light"),
}
KEYS
/usr/bin/cosmic-comp --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${grid_pid:-} ${light_pid:-} ${app:-} ${wall:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]] || { tail "$HOME/render.log"; exit 1; }
export WAYLAND_DISPLAY="${socket##*/}"
echo init > "$HOME/phase"
python3 -B ../cosmic-search-light/tests/scene.py backdrop >"$HOME/bg.log" 2>&1 & bg=$!
sleep 1
python3 -B - <<'PY' > "$HOME/app.log" 2>&1 &
from grid import *
style()
w=Gtk.Window()
ui=Grid(w)
w.connect('destroy',Gtk.main_quit)
w.show()
last=''
def phase():
    global last
    mode=(Path.home()/'phase').read_text().strip()
    if last!=mode:
        last=mode
        if mode=='few':
            ui.items=ui.apps[:6]
            ui.schedule()
        if mode=='search':
            ui.entry.set_text('微信')
        if mode=='stop':
            w.destroy()
            return False
    rect=ui.panel.get_allocation()
    r=ui.buttons[0].get_allocation() if ui.buttons else None
    active=ui.panel.get_style_context().has_class('frosted')
    (Path.home()/'geometry').write_text(f'{rect.x} {rect.y} {rect.width} {rect.height} {int(active)} {len(ui.items)} {r.width if r else 0} {r.height if r else 0}')
    return True
GLib.timeout_add(100,phase)
Gtk.main()
PY
app=$!
for mode in full blue few search; do
    echo "$mode" > "$HOME/phase"
    if [[ $mode == full ]]; then sleep 2; else sleep 1; fi
    if [[ ! -s $HOME/geometry ]]; then tail -30 "$HOME/app.log"; exit 1; fi
    cp "$HOME/geometry" "$HOME/$mode.txt"
    echo "$mode $(cat "$HOME/geometry")"
    capture "$HOME/$mode.png"
done
echo stop > "$HOME/phase"
wait "$app"
unset app
tail -10 "$HOME/app.log"
if [[ -f tests/key.py ]]; then
    python3 -B tests/wall.py >"$HOME/wall.log" 2>&1 & wall=$!
    sleep 1
    python3 -B grid.py --gapplication-service > "$HOME/grid.log" 2>&1 & grid_pid=$!
    python3 -B ../cosmic-search-light/light.py --gapplication-service > "$HOME/light.log" 2>&1 & light_pid=$!
    step=0
    grid=io.github.theonegis.CosmicAppGrid
    light=io.github.theonegis.CosmicSearchLight
    gdbus wait --session --timeout 5 "$grid"
    gdbus wait --session --timeout 5 "$light"
    for k in Super_L Super_L+slash Alt_L+space Alt_L+space; do
        python3 tests/key.py "$k"
        sleep 0.6
        ! busctl --user list | grep -E "Cosmic(Launcher|AppLibrary)" || exit 1
        capture "$HOME/step$step.png"
        step=$((step+1))
    done
    step=0
    for k in Super_L+space w e BackSpace Escape Super_L+space Super_L+space Super_L+space inside outside Super_L+space w outside Super_L+space Escape Super_L+space w Home Delete Escape; do
        python3 tests/key.py "$k"
        if [[ $step == 0 ]]; then
            gdbus wait --session --timeout 4 "$grid"
            gdbus call --session --dest "$grid" --object-path /io/github/theonegis/CosmicAppGrid --method org.freedesktop.Application.Activate '{}'
        fi
        if [[ $k == Super_L+space ]]; then sleep 1; else sleep 0.75; fi
        step=$((${step:-0} + 1))
        capture "$HOME/key$step.png"
        if [[ $step == 1 ]]; then
            python3 tests/key.py hover
            sleep 1
            capture "$HOME/hover.png"
        fi
    done
    # Add and remove a desktop entry between activations. Compare the
    # filtered view without launching any matching apps.
    mkdir -p "$XDG_DATA_HOME/applications"
    probe="$XDG_DATA_HOME/applications/local.zqx.demo.desktop"
    for state in before during after; do
        if [[ $state == during ]]; then
            printf '[Desktop Entry]\nType=Application\nName=Zqx Demo\nExec=/usr/bin/true\nIcon=folder\n' > "$probe"
        elif [[ $state == after ]]; then
            mv "$probe" "$HOME/removed.desktop"
        fi
        sleep 1.6
        for panel in cosmic-app-grid cosmic-search-light; do
            "$HOME/$panel"
            sleep 0.6
            for letter in z q x; do python3 tests/key.py "$letter"; done
            sleep 0.65
            capture "$HOME/$panel-$state.png"
            "$HOME/$panel"
            sleep 0.3
        done
    done
    COSMIC_SEARCH_LIGHT_BLUR=0 "$HOME/cosmic-search-light"
    sleep 0.6
    capture "$HOME/plain.png"
    "$HOME/cosmic-search-light"
    kill -0 "$grid_pid" "$light_pid"
fi
python3 -B tests/check.py
