#!/bin/bash
set -eu
cd "$(dirname "$0")"
mkdir -p build/bin
strip -o build/bin/cosmic-weather build/weather/target/debug/cosmic-weather
for app in build/bin/*; do
    if ldd -r "$app" | grep -E 'not found|undefined symbol'; then exit 1; fi
done
