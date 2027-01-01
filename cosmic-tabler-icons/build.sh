#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --manifest-path ../cosmic-shell-kit/Cargo.toml --locked --release
mkdir -p build
python3 generate.py
python3 check.py
./weather.sh
./package.sh
