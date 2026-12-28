#!/bin/bash
set -eu
cd "$(dirname "$0")"
for mode in files-image files-text files files-zip; do
  if ! ./test.sh "$mode" >"$mode.log" 2>&1; then
    tail -24 "$mode.log"
    exit 1
  fi
  dir=$(head -1 "$mode.log")
  echo "$mode OK $dir"
  grep -E '^b (true|false)' "$mode.log" || true
  montage "$dir"/{before,preview,after}.png -tile 3x1 -geometry 340x225 "$mode.png"
done
