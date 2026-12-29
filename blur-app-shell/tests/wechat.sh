#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    export HOME="$(mktemp -d "$PWD/build/session-XXXXXX")"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/wechat.sh --inside
fi
[[ "$HOME" == "$PWD"/build/session-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
export GDK_BACKEND=wayland
dir="$XDG_CONFIG_HOME/blur-app-shell"
mkdir -p "$dir"
"${TEST_COMP:-build/cosmic-comp}" --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
echo "$HOME"
for kind in main main-alpha main-shadow picker picker-solid control control-shadow; do
    WAYLAND_DEBUG=client python3 tests/wechat-window.py "$kind" >"$HOME/$kind.log" 2>&1 & fg=$!
    sleep 1.4
    grep 'set_app_id' "$HOME/$kind.log" | head -1
    import -window root "$HOME/$kind.png"
    kill "$fg"
    wait "$fg" || :
    sleep .35
done
python3 - <<'PY'
from pathlib import Path
from PIL import Image
for kind in ("main", "main-alpha", "main-shadow", "picker", "picker-solid", "control", "control-shadow"):
    image = Image.open(Path.home() / (kind + ".png")).convert("RGB")
    background = image.getpixel((0, 350))
    assert image.getpixel((400, 350)) == (255, 255, 255)

    if kind.startswith("picker"):
        white = (255, 255, 255)
        x = 279 if kind == "picker" else 255
        row = [image.getpixel((i,350)) for i in range(1280)]
        col = [image.getpixel((640,i)) for i in range(800)]
        assert row.index(white)==x and image.getpixel((x,col.index(white)))!=white,kind
        for line in (row,col):
            for side in (line,line[::-1]):
                i=side.index(white)
                edge=side[i-50:i]
                assert len(set(edge))>=3 and edge[-1]!=background,(kind,edge)
                assert all(all(a<=b for a,b in zip(px,background)) for px in edge),kind
    else:
        # Native ARGB main windows still require rounded clipping. The outer
        # focus line must touch the body, including when the client paints a halo.
        white = (255, 255, 255)
        row = [image.getpixel((x,350)) for x in range(1280)]
        first = row.index(white)
        assert first == (280 if kind.endswith("-shadow") else 256), (kind, first)
        for line in (row, [image.getpixel((640,y)) for y in range(900)]):
            for side in (line,line[::-1]):
                i = side.index(white)
                assert len(set(side[i-4:i-1])) == 1 and side[i-2] not in (background,white), kind
                assert side[i-1] not in (background,white), kind
        top = next(y for y in range(900) if image.getpixel((640,y)) == white)
        assert image.getpixel((first,top)) != white, (kind, "not clipped")
        print("framed:",kind)
print("PASS: WeChat square pickers gain rounding and shadow, main windows have flush, rounded frames")
PY
