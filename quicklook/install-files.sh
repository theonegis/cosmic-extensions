#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
test "$(dpkg-query -W -f='${Version}' cosmic-files)" = '1.12.0~1797976563~26.04~667f859'
dest="$HOME/.local/lib/cosmic-quicklook"
launcher="$HOME/.local/bin/cosmic-files"
if [[ -e "$launcher" ]] && ! cmp -s cosmic-files "$launcher"; then
    echo "Existing launcher: $launcher" >&2
    exit 1
fi
applet="$HOME/.local/bin/cosmic-files-applet"
if [[ -e "$applet" ]] && ! cmp -s cosmic-files-applet "$applet"; then
    echo "Existing launcher: $applet" >&2
    exit 1
fi
test -x files/target/release/cosmic-files-applet
install -Dm755 files/target/release/cosmic-files "$dest/cosmic-files.new"
mv "$dest/cosmic-files.new" "$dest/cosmic-files"
install -Dm755 cosmic-files "$launcher"
install -Dm755 files/target/release/cosmic-files-applet "$dest/cosmic-files-applet.new"
mv "$dest/cosmic-files-applet.new" "$dest/cosmic-files-applet"
install -Dm755 cosmic-files-applet "$applet"
