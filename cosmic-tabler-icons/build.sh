#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
./maintain.py --stage
mkdir -p build
python3 generate.py
python3 check.py
./weather.sh
./package.sh
