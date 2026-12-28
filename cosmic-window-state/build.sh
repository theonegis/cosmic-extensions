#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
src=../blur-app-shell/build/cosmic-comp-0.1~1798052684~26.04~2b5c481
if [[ ! -d $src ]]; then bash ../blur-app-shell/build.sh; fi
if [[ -f $src/src/shell/ely_state.rs ]]; then
    patch --batch -R -p1 -d "$src" < legacy-ely.patch
fi
if ! patch --dry-run --force -R -p1 -d "$src" < window-state.patch >/dev/null; then
    patch --dry-run --batch --forward -p1 -d "$src" < window-state.patch
    patch --batch --forward -p1 -d "$src" < window-state.patch
fi
bash ../blur-app-shell/build.sh
