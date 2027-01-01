#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
root=$(realpath ../..)
case "${1:-}" in weather|time|battery) ;; *) exit 2;; esac
out=$root/cosmic-panel-frost/build/$1
if [[ ${2:-} != inner ]]; then
 unset WAYLAND_DISPLAY WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS DISPLAY XAUTHORITY FCITX_ADDON_DIRS COSMIC_NOTIFICATIONS DAEMON_NOTIFICATIONS_FD PANEL_NOTIFICATIONS_FD
 export HOME="$(mktemp -d /tmp/panel-probe-XXXXXXXX)"
 trap 'rm -rf -- "$HOME"' EXIT
 export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_RUNTIME_DIR="$HOME/run" XDG_STATE_HOME="$HOME/.local/state"
 mkdir -m700 "$XDG_RUNTIME_DIR"
 export COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland
 mkdir -p "$out" "$HOME/.local/bin"
 ln -s "$root/cosmic-panel-frost/target/release/cosmic-panel-frost" "$HOME/.local/bin/"
 export TEST_WEATHER="${TEST_WEATHER:-$root/cosmic-weather/target/release/cosmic-weather}"
 export TEST_KIT="${TEST_KIT:-$root/cosmic-shell-kit/target/release/cosmic-shell-kit}"
 xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session -- bash nested.sh "$1" inner 2>"$out/run.log"
 exit
fi
[[ "$HOME" == /tmp/panel-probe-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]

cfg=$XDG_CONFIG_HOME/cosmic
panel=$cfg/com.system76.CosmicPanel.Panel/v1
mkdir -p "$panel" "$cfg/com.system76.CosmicPanel/v1" "$XDG_DATA_HOME/applications" "$HOME/bin" "$XDG_CONFIG_HOME/cosmic-weather"
echo '["Panel"]' > "$cfg/com.system76.CosmicPanel/v1/entries"
echo 'Some(["org.test.Widget"])' > "$panel/plugins_center"
echo 'Some(([],[]))' > "$panel/plugins_wings"
echo '"Panel"' > "$panel/name"
echo 'Top' > "$panel/anchor"
echo 'XS' > "$panel/size"
python3 - <<'PY'
import os,time,json,pathlib
weather=dict(temp=9,desc='多云',icon='few-clouds',metrics='湿度 50%',stamp='',source='测试',fetched=int(time.time()),hours=[],days=[])
city=dict(name='西安',area='陕西 · 中国',country='CN',province='陕西',lat=34.,lon=108.,zone='Asia/Shanghai')
(pathlib.Path(os.environ['XDG_CONFIG_HOME'])/'cosmic-weather/cities.json').write_text(json.dumps(dict(cities=[dict(city=city,weather=weather)],show_name=False)))
PY
app="$TEST_WEATHER"
if [[ $1 == time ]];then app=/usr/bin/cosmic-applet-time;fi
if [[ $1 == battery ]]; then app="$HOME/bin/battery"; printf '#!/bin/sh\nexec "%s" battery\n' "$TEST_KIT" >"$app"; chmod +x "$app"; fi
printf '#!/bin/bash\nWAYLAND_DEBUG=client exec "%s" 2>"%s"\n' "$app" "$out/applet.log" >"$HOME/bin/widget"
chmod +x "$HOME/bin/widget"
cat > "$XDG_DATA_HOME/applications/org.test.Widget.desktop" <<DESK
[Desktop Entry]
Name=Test
Type=Application
Exec=$HOME/bin/widget
Icon=weather-few-clouds-symbolic
X-CosmicApplet=true
X-HostWaylandDisplay=true
DESK
WAYLAND_DEBUG=server /usr/bin/cosmic-comp --no-xwayland >"$out/comp.log" 2>&1 & comp=$!
trap 'kill ${p:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}" XDG_CURRENT_DESKTOP=COSMIC
WAYLAND_DEBUG=client "$root/cosmic-panel-frost/launcher" >"$out/panel.log" 2>&1 & p=$!
sleep 7
python3 click.py "$out"
kill -0 "$p"
[[ $(readlink /proc/$p/exe) == /usr/bin/cosmic-panel ]]
pgrep -P "$p" -f 'cosmic-panel-frost --relay' >/dev/null
python3 trace.py "$out/comp.log"
