#!/bin/bash
set -eu
cd "$(dirname "$0")"
mkdir -p build/bin
strip -o build/bin/cosmic-weather build/weather/target/release/cosmic-weather
linkage=$(ldd -r build/bin/cosmic-weather)
if grep -E 'not found|undefined symbol' <<<"$linkage"; then exit 1; fi
