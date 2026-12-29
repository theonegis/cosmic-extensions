#!/bin/bash
# Only send input inside an isolated Xvfb and nested COSMIC session.
set -euo pipefail
cd "$(dirname "$0")"
if [[ ${1:-} != --inner ]]; then
    deps="$PWD/../blur-app-shell/build/deps/usr"
    if [[ -d "$deps/bin" && -z ${TEST_PROBE:-} ]]; then
        export PATH="$deps/bin:$PATH" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    fi
    if [[ ${1:-} == --desktop ]]; then
        export TEST_DESKTOP=1
        export TEST_FILES="${TEST_FILES:-$PWD/files/target/release/cosmic-files-applet}"
    fi
    export TEST_FILES="${TEST_FILES:-$PWD/files/target/release/cosmic-files}"
    unset DBUS_SESSION_BUS_ADDRESS COSMIC_SESSION_SOCK XDG_ACTIVATION_TOKEN WAYLAND_SOCKET WAYLAND_DISPLAY
    HOME=$(mktemp -d /tmp/default-open.XXXXXX)
    export HOME
    echo "$HOME"
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    export XDG_CURRENT_DESKTOP=COSMIC XDG_SESSION_TYPE=wayland COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 GTK_A11Y=none GIO_USE_VFS=local
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export XDG_DATA_DIRS="$HOME/system" XDG_CONFIG_DIRS="$HOME/config"
    mkdir -p "$HOME/system" "$HOME/config" "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME" "$HOME/Samples"
    ln -s /usr/share/{mime,icons,glib-2.0} "$HOME/system/"
    if [[ ${TEST_PROBE:-} == 1 ]]; then
        trap 'rm -rf -- "$HOME"' EXIT
    fi
    xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash test-default.sh --inner
    exit
fi
[[ $HOME == /tmp/default-open.* && $DISPLAY =~ ^:[0-9]+$ && $XDG_RUNTIME_DIR == "$HOME/run" ]]
if [[ ${TEST_DESKTOP:-} == 1 ]]; then
    # Simulate an existing, large file chooser on a desktop with window memory.
    mkdir -p "$XDG_STATE_HOME/cosmic-window-state"
    echo '204 113 877 640 0' >"$XDG_STATE_HOME/cosmic-window-state/com.system76.CosmicFilesDialog.state"
fi
"${TEST_COMP:-/usr/bin/cosmic-comp}" --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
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
    env -u DISPLAY WAYLAND_DEBUG=client RUST_LOG=mime-apps=debug "$TEST_FILES" >"$HOME/files.log" 2>&1 & client=$!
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
    if os.getenv('TEST_PROBE') and os.getenv('TEST_STOCK'):
        # The stock desktop normally starts at the left. Probe only file opening.
        original=next((home/'Desktop').iterdir())
        double_click(None, desktop_x=54)
        if not (home/'opened').exists():
            double_click(None)
        key(0xff0d)
        time.sleep(.5)
        actual=(home/'opened').read_text().splitlines()
        print(actual, flush=True)
        if actual != ['ZZZ '+str(original)]*2:
            if 'AAA '+str(original) in actual:
                raise SystemExit(10)
            raise AssertionError(actual)
        print('PASS: stock desktop association')
        raise SystemExit
    # The now-empty top left must not activate the file.
    double_click(None, desktop_x=54)
    assert not (home/'opened').exists()
    double_click(None)
    assert (home/'opened').read_text().splitlines()==['ZZZ '+str(next((home/'Desktop').iterdir()))]
    print('PASS: desktop top left empty, top right double click')
    # The original file is still selected. Enter opens it, not a name editor.
    original=next((home/'Desktop').iterdir())
    key(0xff0d)
    time.sleep(.4)
    assert (home/'opened').read_text().splitlines()==['ZZZ '+str(original)]*2
    key(32)
    time.sleep(.6)
    import re, subprocess
    log=(home/'files.log').read_text()
    # Compare actual Wayland geometry with the size requested by the content.
    bounds=re.findall(r'set_window_geometry\(0, 0, (\d+), (\d+)\)',log)
    minimum=re.findall(r'set_min_size\((\d+), (\d+)\)',log)
    assert bounds and minimum, 'Space did not open a rename dialog'
    assert bounds[-1]==minimum[-1], (bounds[-1], minimum[-1])
    key(0xff50)  # Home, without clicking the field
    for ch in '2026 ':
        key(ord(ch))
    subprocess.run(['import','-window','root',str(home/'rename.png')],check=True)
    key(0xff0d)
    time.sleep(1)
    renamed=original.with_name('2026 '+original.name)
    assert renamed.is_file() and not original.exists(), list(renamed.parent.iterdir())
    assert renamed.read_text()=='test content\n'
    assert len((home/'opened').read_text().splitlines())==2
    print('PASS: Enter opens, Space renames, native size, focus, prefix and space preserved')
    # Re-open with F2, change the field and cancel. Do not open the document.
    def select_icon():
        # COSMIC gives keyboard focus to the desktop layer on pointer input.
        t.XTestFakeMotionEvent(d,0,1226,54,0)
        for state in (1,0):
            t.XTestFakeButtonEvent(d,1,state,0)
            x.XSync(d,0)
            time.sleep(.08)
    select_icon()
    key(0xffbf)
    time.sleep(.6)
    assert (home/'files.log').read_text().count('.get_toplevel(')==2
    key(ord('7'))
    key(0xff1b)
    time.sleep(.4)
    assert renamed.is_file()
    log=(home/'files.log').read_text()
    assert len(re.findall(r'xdg_toplevel#\d+\.destroy\(',log))==2
    assert len((home/'opened').read_text().splitlines())==2
    select_icon()
    key(0xff0d)
    time.sleep(.5)
    assert (home/'opened').read_text().splitlines()==['ZZZ '+str(original)]*2+['ZZZ '+str(renamed)]
    print('PASS: F2 reopens, Esc cancels, Enter opens renamed file')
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
expected=['ZZZ '+str(p) for p in paths]+['AAA '+str(paths[3]),'ZZZ '+str(paths[3])]
if actual != expected:
    if actual and actual[0] == 'AAA '+str(paths[0]):
        raise SystemExit(10)
    raise AssertionError(expected)
print('PASS: six double clicks, changed defaults, Enter')
PY
import -window root "$HOME/after.png"
cat "$HOME/opened"
