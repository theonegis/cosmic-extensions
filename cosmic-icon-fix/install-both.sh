#!/bin/bash
# Update an existing DAM installation without reinstalling shortcut policies.
set -euo pipefail
cd "$(dirname "$0")"
if [[ -d "$HOME/.local/lib/cosmic-workspaces-icons" ]]; then
    ./install.sh --migrate
fi
./build.sh
../cosmic-switcher/scripts/build test --locked
make -C ../cosmic-switcher update
./install.sh
