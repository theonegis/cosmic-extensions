#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
bin="$HOME/.local/bin"
base="$HOME/.local/lib/cosmic-panel-ime"
panel="$bin/cosmic-panel"
weather="$bin/cosmic-weather"
replace() {
    local tmp
    tmp=$(mktemp "$2.XXXXXX")
    install -m755 "$1" "$tmp"
    mv -Tf "$tmp" "$2"
}
if [[ -e "$panel" || -L "$panel" ]]; then
    cmp -s launcher "$panel" || { echo "已存在其他面板启动器，停止安装"; exit 1; }
fi
if [[ ${1:-} == --remove ]]; then
    if [[ -f "$base/weather.previous" && -f "$base/weather.sha256" ]] && sha256sum -c --status "$base/weather.sha256"; then
        replace "$base/weather.previous" "$weather"
    fi
    if [[ -f "$panel" ]]; then mv -Tf "$panel" "$base/launcher.disabled"; fi
    exit 0
fi
[[ $(dpkg-query -W -f='${Version}' cosmic-panel) == "$(cat version)" ]]
[[ -x build/panel/target/release/cosmic-panel && -x "$weather" ]]
if [[ -n ${1:-} ]]; then
    [[ $(realpath "$1") == "$(realpath ../cosmic-weather/target/release/cosmic-weather)" && -x "$1" ]] || {
        echo "请先构建并指定 cosmic-weather 的 Release 版本" >&2
        exit 1
    }
fi
mkdir -p "$base"
if [[ ! -f "$base/weather.previous" ]]; then cp -p "$weather" "$base/weather.previous"; fi
if [[ ! -d "$base/backup" ]]; then
    mkdir "$base/backup"
    cp -a "$HOME"/.config/cosmic/com.system76.CosmicPanel* "$base/backup/"
fi
install -m644 version "$base/version"
replace build/panel/target/release/cosmic-panel "$base/cosmic-panel"
if [[ -n ${1:-} ]]; then
    [[ -x "$1" ]]
    replace "$1" "$weather"
    sha256sum "$weather" > "$base/weather.sha256"
fi
replace launcher "$panel"
