#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p build
cargo build --locked --release -j 4
target=${CARGO_TARGET_DIR:-target}
install -m755 "$target/release/dam-locker" build/dam-locker
if [[ ${1:-} == --test ]]; then
    cargo test --locked --release -j 4 --bin dam-locker
    cargo test --locked --release -j 4 --test nested --no-run --message-format=json |
        python3 -c 'import json,sys,shutil
exe, = [m["executable"] for m in map(json.loads,sys.stdin)
        if m.get("executable") and m["target"]["name"]=="nested"]
shutil.copy(exe,"build/nested")'
    bash tests/lock.sh
fi
