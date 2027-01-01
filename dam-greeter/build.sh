#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
if ! pkg-config --exists 'gtk4 >= 4.12';then
    export PKG_CONFIG_PATH="$PWD/../cosmic-overlays/build/pkgconfig:${PKG_CONFIG_PATH:-}"
fi
pkg-config --print-errors --exists 'gtk4 >= 4.12'
cargo build --locked --release -j "${JOBS:-3}"
mkdir -p build
install -m755 "${CARGO_TARGET_DIR:-target}/release/dam-greeter" build/dam-greeter
build/dam-greeter --check
