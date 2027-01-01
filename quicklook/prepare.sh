#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
[[ -f peek.deb ]] || curl -fLSs https://github.com/Magnetar-OS/peek/releases/download/v2.5.4/magnetar-peek_2.5.4_amd64.deb -o peek.deb
echo 'f20903a202007011ace31f63594c0a15d01d214a9102791c2bc75604003e21bc  peek.deb' | sha256sum -c -
dpkg-deb -x peek.deb pkg
