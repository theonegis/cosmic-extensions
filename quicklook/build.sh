#!/bin/bash
set -eu
cd "$(dirname "$0")/files"
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_LTO=false
cargo build --release --frozen --bin cosmic-files -j5
cargo build --release --frozen -p cosmic-files-applet -j5
