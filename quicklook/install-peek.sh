#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
echo 'f20903a202007011ace31f63594c0a15d01d214a9102791c2bc75604003e21bc  peek.deb' | sha256sum -c -
prefix="$HOME/.local"
service="$prefix/share/dbus-1/services/org.gnome.NautilusPreviewer.service"
if [[ -e "$service" ]] && ! grep -Fxq "Exec=$prefix/bin/magnetar-peek" "$service"; then
    echo "Existing preview service: $service" >&2
    exit 1
fi
install -Dm755 pkg/usr/bin/magnetar-peek "$prefix/bin/magnetar-peek"
for asset in pkg/usr/share/{applications,metainfo,icons/hicolor/*/apps}/com.magnetaros.Peek* pkg/usr/share/man/man1/magnetar-peek.1; do
    install -Dm644 "$asset" "$prefix/${asset#pkg/usr/}"
done
install -d "$(dirname "$service")"
printf '[D-BUS Service]\nName=org.gnome.NautilusPreviewer\nExec=%s/bin/magnetar-peek\n' "$prefix" > "$service"
update-desktop-database "$prefix/share/applications"
