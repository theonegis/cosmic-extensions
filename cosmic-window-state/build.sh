#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
exec bash ../blur-app-shell/build.sh
