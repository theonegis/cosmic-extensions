#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --manifest-path native/Cargo.toml --target-dir build/native --locked --release "$@"
