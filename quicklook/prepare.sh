#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
version='1.12.0~1797976563~26.04~667f859'
archive="cosmic-files_${version}.tar.xz"
[[ -f "$archive" ]] || apt-get source --download-only "cosmic-files=$version"
echo "8152de3edf9888d9730f4f9147e3221285c2f8d20df5f0670c61cf0413f05a52  $archive" | sha256sum -c -
if [[ ! -d files ]]; then
    mkdir files
    tar xf "$archive" -C files --strip-components=1
    (cd files && tar xf vendor.tar && patch -p1 < ../preview.patch)
fi
if ! patch -d files --dry-run --force -R -p1 < unified.patch >/dev/null; then
    patch -d files --batch --forward -p1 < unified.patch
fi
if ! patch -d files --dry-run --force -R -p1 < default-open.patch >/dev/null; then
    patch -d files --batch --forward -F0 -p1 < default-open.patch
fi
[[ -f peek.deb ]] || curl -fLSs https://github.com/Magnetar-OS/peek/releases/download/v2.5.4/magnetar-peek_2.5.4_amd64.deb -o peek.deb
echo 'f20903a202007011ace31f63594c0a15d01d214a9102791c2bc75604003e21bc  peek.deb' | sha256sum -c -
dpkg-deb -x peek.deb pkg
