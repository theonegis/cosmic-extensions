#!/bin/bash
set -eu
cd "$(dirname "$0")/build/weather"
cargo +stable build --frozen -j2
