#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
version='1.12.0~1797976563~26.04~667f859'
archive="cosmic-files_${version}.tar.xz"
[[ -f "$archive" ]] || apt-get source --download-only "cosmic-files=$version"
echo "8152de3edf9888d9730f4f9147e3221285c2f8d20df5f0670c61cf0413f05a52  $archive" | sha256sum -c -
# Recreate only the scratch sources. Never patch an older mixed checkout.
mkdir -p build
work=$(mktemp -d "$PWD/build/prepare.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/files"
tar xf "$archive" -C "$work/files" --strip-components=1
(cd "$work/files" && tar xf vendor.tar && rm -- vendor.tar)
for patchname in preview unified default-open; do
    patch -d "$work/files" --batch --forward -F0 -p1 < "$patchname.patch"
done
if [[ -e build/split ]]; then
    mv build/split "$work.old"
fi
if ! mv "$work" build/split; then
    if [[ -d "$work.old" ]]; then mv "$work.old" build/split; fi
    exit 1
fi
trap - EXIT
if [[ -d "$work.old" ]]; then rm -rf -- "$work.old"; fi
[[ -f peek.deb ]] || curl -fLSs https://github.com/Magnetar-OS/peek/releases/download/v2.5.4/magnetar-peek_2.5.4_amd64.deb -o peek.deb
echo 'f20903a202007011ace31f63594c0a15d01d214a9102791c2bc75604003e21bc  peek.deb' | sha256sum -c -
dpkg-deb -x peek.deb pkg
