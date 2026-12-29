#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
WINDOW_STATE=1 exec bash ../blur-app-shell/build.sh
