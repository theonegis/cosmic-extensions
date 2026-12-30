#!/usr/bin/env bash
# Compile the independent GTK settings tool, never the compositor.
set -euo pipefail
cd "$(dirname "$0")"
if ! pkg-config --exists 'gtk4 >= 4.12' && [[ -f ../cosmic-overlays/build/pkgconfig/gtk4.pc ]]; then
    export PKG_CONFIG_PATH="$PWD/../cosmic-overlays/build/pkgconfig:${PKG_CONFIG_PATH:-}"
fi
pkg-config --print-errors --exists 'gtk4 >= 4.12'
export CARGO_TARGET_DIR="$PWD/build/ui-target"
cargo build --manifest-path settings/Cargo.toml -j "${JOBS:-2}" --locked --release
if [[ ${1:-} == --test ]]; then
    cargo test --manifest-path settings/Cargo.toml -j "${JOBS:-2}" --locked --release
    cargo test --manifest-path settings/Cargo.toml -j "${JOBS:-2}" --locked --release -- --ignored
fi
