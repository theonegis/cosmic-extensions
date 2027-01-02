#!/bin/bash
# Exercise the real session manager, compositor and lockers. No host bus,
# power operation, PAM request or user input. /proc contains only this test.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --nested ]]; then
    exec bwrap --die-with-parent --unshare-pid --unshare-net --ro-bind /usr /usr --ro-bind /etc /etc \
        --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
        --ro-bind "$PWD" "$PWD" --ro-bind-try "$PWD/../blur-app-shell/build/deps" "$(realpath -m ../blur-app-shell/build/deps)" \
        --ro-bind /var/cache/fontconfig /var/cache/fontconfig --chdir "$PWD" \
        --dev /dev --proc /proc --tmpfs /tmp --tmpfs /run \
        --ro-bind "$PWD/build/dam-greeter" /usr/local/lib/dam-greeter/dam-greeter \
        /bin/bash tests/isolate.sh tests/entry.sh
fi
[[ $HOME == /tmp/dam-native-test-* && $XDG_RUNTIME_DIR == "$HOME/run" && $DISPLAY == :* ]]
[[ -z ${WAYLAND_DISPLAY:-} && -z ${WAYLAND_SOCKET:-} && ! -S /run/dbus/system_bus_socket ]]
export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" XDG_SESSION_ID=test
export XDG_CONFIG_DIRS="$HOME/config" XDG_CURRENT_DESKTOP=COSMIC XDG_SESSION_TYPE=wayland
mkdir -m 700 -p "$HOME/.local/bin" "$HOME/config"
entry="$HOME/.local/bin/cosmic-greeter"
ln -s missing "$entry"
if bash lock-entry.sh --enable 2>/dev/null; then exit 1; fi
[[ $(readlink "$entry") == missing ]]
unlink "$entry"
bash lock-entry.sh --enable
bash lock-entry.sh --status
# The release is already mounted in the private namespace. Simulate the old
# manifest left by install.py --upgrade. No real installer or sudo is run.
manifest="$HOME/.local/state/dam-lock-entry/original.sha256"
cp "$manifest" "$HOME/expected"
sed -i '1s/^[^ ]*/invalid/' "$manifest"
if bash lock-entry.sh --upgrade 2>/dev/null; then exit 1; fi
cp "$HOME/expected" "$manifest"
sed -i '2s/^[^ ]*/old/' "$manifest"
bash lock-entry.sh --upgrade
cmp "$manifest" "$HOME/expected"
bash lock-entry.sh --status
echo "PASS upgrade record refresh, guarded stock and unchanged user entry"
if bash lock-entry.sh --enable 2>/dev/null; then exit 1; fi
cmp build/dam-lock-entry "$entry"
stock_version=$(/usr/bin/cosmic-greeter --version)
[[ -n $stock_version && $("$entry" --version) == "$stock_version" ]]
# Do not start any real applets or desktop settings daemons.
for app in cosmic-{settings-daemon,panel,notifications,app-library,launcher,workspaces,osd,osk,bg,files-applet,idle}; do
    printf '#!/bin/sh\nexec /usr/bin/sleep 90\n' > "$HOME/.local/bin/$app"
    chmod 700 "$HOME/.local/bin/$app"
done
timeout 35 python3 -Bu tests/entry.py
bash lock-entry.sh --rollback
[[ ! -e $entry && ! -L $entry && ! -e $HOME/.local/state/dam-lock-entry ]]
[[ $(PATH="$HOME/.local/bin:/usr/bin" command -v cosmic-greeter) == /usr/bin/cosmic-greeter ]]
echo "PASS guarded install and rollback"
