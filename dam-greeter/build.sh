#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --locked --release -j "${JOBS:-3}"
mkdir -p build
install -m755 "${CARGO_TARGET_DIR:-target}/release/dam-greeter" build/dam-greeter
install -m755 "${CARGO_TARGET_DIR:-target}/release/dam-lock-entry" build/dam-lock-entry
build/dam-greeter --check
if [[ ${1:-} == --test ]]; then
    cargo test --locked --release --lib --bins
    cargo test --locked --release --test nested --no-run --message-format=json |
        python3 -c 'import json,sys,shutil
exe, = [m["executable"] for m in map(json.loads,sys.stdin)
        if m.get("executable") and m["target"]["name"]=="nested"]
shutil.copy(exe,"build/nested")'
    python3 -B -m unittest discover -s tests
    for mode in light dark fallback; do TEST_THEME=$mode bash tests/mock.sh; done
    bash tests/lock.sh
fi
