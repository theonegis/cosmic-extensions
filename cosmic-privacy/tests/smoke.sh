#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
if [[ ${1:-} != --inside ]];then
    mkdir -p build
    export XDG_RUNTIME_DIR=$(mktemp -d "$PWD"/build/private-XXXXXXXX)
    unset DBUS_SESSION_BUS_ADDRESS WAYLAND_DISPLAY WAYLAND_SOCKET PIPEWIRE_REMOTE PULSE_SERVER
    export PIPEWIRE_RUNTIME_DIR=$XDG_RUNTIME_DIR
    export XDG_CONFIG_HOME=$XDG_RUNTIME_DIR/config XDG_STATE_HOME=$XDG_RUNTIME_DIR/state XDG_DATA_HOME=$XDG_RUNTIME_DIR/data XDG_CACHE_HOME=$XDG_RUNTIME_DIR/cache
    mkdir -p "$XDG_CONFIG_HOME"
    echo "$XDG_RUNTIME_DIR"
    exec dbus-run-session -- bash tests/smoke.sh --inside
fi
d=$XDG_RUNTIME_DIR
[[ $d == "$PWD"/build/private-* && $PIPEWIRE_RUNTIME_DIR == "$d" ]]
bin="$PWD/target/release/cosmic-privacy"
pipewire >"$d/pw.log" 2>&1 & pw=$!
trap 'kill ${rec:-} ${mon:-} "$pw" 2>/dev/null || true' EXIT
sleep .5
[[ -S $d/pipewire-0 ]]
"$bin" --daemon >"$d/monitor.log" 2>&1 & mon=$!
sleep 1
"$bin" --status
python3 -B tests/portal.py
# A dummy device and a reader with no automatic routing. No session manager.
pw-cli create-node adapter '{ factory.name=support.null-audio-sink node.name=privacy-null media.class=Audio/Source/Virtual object.linger=true audio.position=[ MONO ] adapter.auto-port-config={ mode=dsp monitor=true position=preserve } }'
pw-record --raw --target=0 --channels=1 -P '{ node.name=privacy-reader adapter.auto-port-config={ mode=dsp position=preserve } }' - >/dev/null 2>"$d/reader.log" & rec=$!
sleep .6
out=$(pw-link -o |awk '/^privacy-null:/ {print;exit}')
in=$(pw-link -i |awk '/^privacy-reader:/ {print;exit}')
[[ -n $out && -n $in ]] || { pw-link -oi;exit 1; }
pw-link "$out" "$in"
sleep .6
"$bin" --status
python3 -c 'import json,sys; assert any(i["kind"]=="Mic" for i in json.load(sys.stdin)["active"])' <"$d/cosmic-privacy/status.json"
kill "$rec";wait "$rec" || true;unset rec
sleep 5.5
python3 -c 'import json,sys; s=json.load(sys.stdin);assert not s["active"] and not s["unavailable"] and len(s["recent"])>=3,s' <"$d/cosmic-privacy/status.json"
echo 'PASS: synthetic recording and idle cleanup'
kill "$mon"; wait "$mon" || true; unset mon
cp "$d/cosmic-privacy/status.json" "$d/before.json"
"$bin" --daemon >"$d/restart.log" 2>&1 & mon=$!
sleep 1
kill -0 "$mon"
python3 - "$d" <<'PYTHON'
import json, sys
from pathlib import Path
d=Path(sys.argv[1])
before=json.loads((d/'before.json').read_bytes())
after=json.loads((d/'cosmic-privacy/status.json').read_bytes())
assert before['recent']==after['recent'] and not after['active'] and not after['unavailable']
PYTHON
echo 'PASS: live upgrade retains only completed activities'
