#!/bin/bash
set -eu
cd "$(dirname "$0")/build/weather"
# Use a dedicated output tree: the unmodified app has the same Cargo package name.
cargo +stable build --frozen --release --target-dir target -j"${JOBS:-2}"
