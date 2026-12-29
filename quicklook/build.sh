#!/bin/bash
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="$PWD/files/target"
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_LTO=false
(cd build/split/files && cargo build --release --frozen --bin cosmic-files -j5)
(cd build/split/files-applet && cargo build --release --frozen -p cosmic-files-applet -j5)
