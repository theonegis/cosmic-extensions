#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
v=$(cat version)
[[ $(dpkg-query -W -f='${Version}' cosmic-panel) == "$v" ]] || { echo "需要 cosmic-panel $v"; exit 1; }
mkdir -p build
cd build
archive="cosmic-panel_${v}.tar.xz"
[[ -f $archive ]] || apt-get source --download-only "cosmic-panel=$v"
echo "51d2330b5cff05ff67dfc1dd429a91606efc8ce2064818e254f733f30b9602c1  $archive" | sha256sum -c -
work=$(mktemp -d "$PWD/panel-stage.XXXXXXXX")
root=$PWD
cleanup() {
    if [[ -e "$work/old" && ! -e "$root/panel" ]]; then
        mv "$work/old" "$root/panel" || return
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
mkdir "$work/new"
tar xf "$archive" --strip-components=1 -C "$work/new"
cd "$work/new"
tar xf vendor.tar
for name in cosmic-panel-ime popup-frame; do
    patch --batch --forward -F0 -p1 < "../../../$name.patch"
done
RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2 cargo build --frozen --release -j5
cd ../..
if [[ -e panel ]]; then mv panel "$work/old"; fi
mv -T "$work/new" panel
