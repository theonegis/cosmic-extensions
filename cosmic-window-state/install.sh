#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
dir="$HOME/.local/lib/blur-app-shell"
version='0.1~1798052684~26.04~2b5c481'
[[ $(dpkg-query -W -f='${Version}' cosmic-comp) == "$version" ]]
[[ $(cat "$dir/installed") == "$version" && -x "$dir/cosmic-comp" ]]
backup="$dir/cosmic-comp.before-window-state"
case ${1:-} in
    --rollback) src="$backup" ;;
    "") src=../blur-app-shell/build/cosmic-comp
        [[ -x "$src" ]] && grep -aq 'cosmic-window-state' "$src" || exit 1
        if [[ ! -e "$backup" ]]; then cp -p "$dir/cosmic-comp" "$backup"; fi ;;
    *) exit 2 ;;
esac
[[ -x "$src" ]]
tmp=$(mktemp "$dir/.window-state.XXXXXX")
install -m755 "$src" "$tmp"
cmp "$src" "$tmp"
mv -Tf "$tmp" "$dir/cosmic-comp"
