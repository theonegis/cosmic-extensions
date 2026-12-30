#!/bin/bash
set -eu
cd "$(dirname "$0")"
mkdir -p build/bin
strip -o build/bin/cosmic-weather build/weather/target/release/cosmic-weather
for app in build/bin/cosmic-applets build/bin/cosmic-weather; do
    linkage=$(ldd -r "$app")
    if grep -E 'not found|undefined symbol' <<<"$linkage"; then exit 1; fi
done
