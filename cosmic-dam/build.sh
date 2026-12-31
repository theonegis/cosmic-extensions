#!/bin/bash
set -eu
cd "$(dirname "$(realpath "$0")")"
if ! pkg-config --exists 'gtk4 >= 4.12'; then
    export PKG_CONFIG_PATH="$PWD/../cosmic-overlays/build/pkgconfig:${PKG_CONFIG_PATH:-}"
fi
pkg-config --print-errors --exists 'gtk4 >= 4.12'
cargo build --release --locked -j "${JOBS:-3}" "$@"
