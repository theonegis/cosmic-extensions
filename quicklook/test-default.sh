#!/bin/bash
# Only send input inside an isolated Xvfb and nested COSMIC session.
set -euo pipefail
cd "$(dirname "$0")"
if [[ ${1:-} != --inner ]]; then
    deps="$PWD/../blur-app-shell/build/deps/usr"
    export PATH="$deps/bin:$PATH" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    if [[ ${1:-} == --desktop ]]; then
        export TEST_DESKTOP=1
        export TEST_FILES="${TEST_FILES:-$PWD/files/target/release/cosmic-files-applet}"
    fi
    export TEST_FILES="${TEST_FILES:-$PWD/files/target/release/cosmic-files}"
    unset DBUS_SESSION_BUS_ADDRESS COSMIC_SESSION_SOCK XDG_ACTIVATION_TOKEN WAYLAND_SOCKET WAYLAND_DISPLAY
    export HOME=$(mktemp -d /tmp/default-open.XXXXXX)
    echo "$HOME"
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    export XDG_CURRENT_DESKTOP=COSMIC XDG_SESSION_TYPE=wayland COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 GTK_A11Y=none GIO_USE_VFS=local
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export XDG_DATA_DIRS="$HOME/system" XDG_CONFIG_DIRS="$HOME/config"
    mkdir -p "$HOME/system" "$HOME/config" "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME" "$HOME/Samples"
    ln -s /usr/share/{mime,icons,glib-2.0} "$HOME/system/"
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash test-default.sh --inner
fi
[[ $HOME == /tmp/default-open.* && $DISPLAY =~ ^:[0-9]+$ && $XDG_RUNTIME_DIR == "$HOME/run" ]]
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${client:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
export WAYLAND_DISPLAY=wayland-1
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
export TEST_WIN=$(xwininfo -root -tree | awk '/1280x800|1280x[67]|[Cc][Oo][Ss][Mm][Ii][Cc]/ {print $1;exit}')
cat >"$HOME/record" <<'EOF'
#!/bin/bash
printf '%s\n' "$*" >> "$HOME/opened"
EOF
chmod +x "$HOME/record"
types='application/vnd.openxmlformats-officedocument.wordprocessingml.document;application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;application/pdf;text/plain;application/zip;image/png;'
for name in AAA ZZZ; do
    printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s/record %s %%F\nMimeType=%s\n' "$name" "$HOME" "$name" "$types" >"$XDG_DATA_HOME/applications/$name.desktop"
done
update-desktop-database "$XDG_DATA_HOME/applications"
{
    echo '[Added Associations]'
    for mime in ${types//;/ }; do echo "$mime=ZZZ.desktop;AAA.desktop;"; done
} >"$XDG_CONFIG_HOME/mimeapps.list"
file="$HOME/Samples/01 中文 #1.docx"
for name in '01 中文 #1.docx' 02.xlsx 03.pdf 04.txt 05.zip 06.png; do
    echo 'test content' >"$HOME/Samples/$name"
done
if [[ ${TEST_DESKTOP:-} == 1 ]]; then
    mkdir "$HOME/Desktop"
    echo 'XDG_DESKTOP_DIR="$HOME/Desktop"' > "$XDG_CONFIG_HOME/user-dirs.dirs"
    cp "$file" "$HOME/Desktop/"
    env -u DISPLAY RUST_LOG=mime-apps=debug "$TEST_FILES" >"$HOME/files.log" 2>&1 & client=$!
else
    printf '\000\002\003\004' >"$HOME/Samples/07.no-handler-test"
    env -u DISPLAY RUST_LOG=mime-apps=debug "$TEST_FILES" --no-daemon "$file" >"$HOME/files.log" 2>&1 & client=$!
fi
sleep 4
import -window root "$HOME/before.png"
python3 - <<'PY'
import os,time,ctypes as c
from pathlib import Path
x=c.CDLL('libX11.so.6')
t=c.CDLL('libXtst.so.6')
x.XOpenDisplay.restype=c.c_void_p
d=c.c_void_p(x.XOpenDisplay(None))
assert d
x.XSetInputFocus(d,int(os.environ['TEST_WIN'],16),2,0)
x.XSync(d,0)
time.sleep(.3)
def key(code):
    for state in (1,0): t.XTestFakeKeyEvent(d,x.XKeysymToKeycode(d,code),state,0)
    x.XSync(d,0)
    time.sleep(.4)
def double_click(row, *, desktop_x=1280-54):
    x0,y0 = (desktop_x,54) if row is None else (520,158+49*row)
    t.XTestFakeMotionEvent(d,0,x0,y0,0)
    x.XSync(d,0)
    time.sleep(.15)
    for _ in range(2):
        for state in (1,0):
            t.XTestFakeButtonEvent(d,1,state,0)
            x.XSync(d,0)
            time.sleep(.04)
    time.sleep(.55)

home=Path.home()
if os.getenv('TEST_DESKTOP'):
    # The now-empty top left must not activate the file.
    double_click(None, desktop_x=54)
    assert not (home/'opened').exists()
    double_click(None)
    assert (home/'opened').read_text().splitlines()==['ZZZ '+str(next((home/'Desktop').iterdir()))]
    print('PASS: desktop top left empty, top right double click')
    raise SystemExit
paths=sorted((home/'Samples').iterdir())[:6]
for i in range(6):
    double_click(i)
(home/'.config/cosmic-mimeapps.list').write_text('[Default Applications]\ntext/plain=AAA.desktop;\n')
time.sleep(1.5)
double_click(3)
(home/'.config/cosmic-mimeapps.list').write_text('[Default Applications]\ntext/plain=ZZZ.desktop;\n')
time.sleep(1.5)
key(0xff0d)
time.sleep(.5)
double_click(6)
actual=(home/'opened').read_text().splitlines()
print(actual,flush=True)
assert actual==['ZZZ '+str(p) for p in paths]+['AAA '+str(paths[3]),'ZZZ '+str(paths[3])]
print('PASS: six double clicks, changed defaults, Enter')
PY
import -window root "$HOME/after.png"
cat "$HOME/opened"
