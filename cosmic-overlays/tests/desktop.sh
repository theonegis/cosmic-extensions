#!/bin/bash
# Nested COSMIC only. No host bus, file associations, desktop data or input.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != inner ]]; then
    test -x target/release/cosmic-overlays
    mkdir -p build
    export HOME="$(mktemp -d "$PWD/build/desktop.XXXXXXXX")"
    echo "$HOME"
    deps="$PWD/../blur-app-shell/build/deps/usr"
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu:$deps/lib/x86_64-linux-gnu"
    unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS COSMIC_NOTIFICATIONS
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    cat >"$HOME/bus.conf" <<'BUS'
<busconfig>
  <type>session</type><listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/>
  </policy>
</busconfig>
BUS
    xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$HOME/bus.conf" -- bash tests/desktop.sh inner
    if [[ ${KEEP_TEST_OUTPUT:-0} != 1 ]];then rm -rf -- "$HOME"; fi
    exit
fi
[[ "$HOME" == "$PWD"/build/desktop.* && "$XDG_RUNTIME_DIR" == "$HOME/run" && -f "$HOME/bus.conf" ]]
export GDK_BACKEND=wayland GIO_USE_VFS=local
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${icons:-} ${widgets:-} "$comp" 2>/dev/null || :' EXIT
sleep 1.7
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
dir="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicFiles/v1"
mkdir -p "$HOME/Desktop/Folder" "$dir" "$HOME/.local/bin" "$XDG_DATA_HOME/applications"
echo '(show_content:false,)' >"$dir/desktop"
printf 'Useful file\n' > "$HOME/Desktop/中文.txt"
touch "$HOME/Desktop/Hidden.pdf"
echo 'Hidden.pdf' >"$HOME/Desktop/.hidden"
cat >"$HOME/.local/bin/cosmic-desktop-widgets" <<'WIDGET'
#!/bin/sh
echo "$@" >>"$HOME/request"
WIDGET
chmod +x "$HOME/.local/bin/cosmic-desktop-widgets"
for app in first second;do
    cat >"$XDG_DATA_HOME/applications/$app.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=$app
Exec=/usr/bin/touch "$HOME/$app" %f
MimeType=text/plain;
ENTRY
done
echo -e '[Default Applications]\ntext/plain=first.desktop;' >"$XDG_CONFIG_HOME/mimeapps.list"
# Start the actual calendar in this private, offline profile.
cards="$XDG_CONFIG_HOME/cosmic-desktop-widgets"
mkdir -p "$cards"
echo '[false,true,false,false]' >"$cards/visible.json"
echo '[{"x":50,"y":40},{"x":724,"y":100}]' >"$cards/layout.json"
widget=../cosmic-desktop-widgets/target/release/cosmic-desktop-widgets
test -x "$widget"
WAYLAND_DEBUG=client "$widget" >"$HOME/widgets.log" 2>&1 & widgets=$!
sleep 1
kill -0 "$widgets"
WAYLAND_DEBUG=client target/release/cosmic-overlays desktop >"$HOME/icons.log" 2>&1 & icons=$!
for _ in {1..100}; do grep -q "set_input_region" "$HOME/icons.log" && break; sleep .1; done
sleep .3
python3 -B tests/desktop.py
grep -q 'layer_enter.*cosmic-desktop-calendar' "$HOME/icons.log"
grep -q 'wl_pointer.*button.*273, 1)' "$HOME/widgets.log"
kill "$widgets"
wait "$widgets" || :
sleep .5
grep -q 'layer_leave' "$HOME/icons.log"
WAYLAND_DEBUG=client "$widget" >"$HOME/second-widget.log" 2>&1 & widgets=$!
sleep 1
WIDGET_LAST=1 python3 -B tests/desktop.py
grep -q 'wl_pointer.*button.*273, 1)' "$HOME/second-widget.log"
kill -0 "$icons"
if grep -E 'CRITICAL|panicked|Gtk-WARNING' "$HOME/icons.log";then exit 1;fi
