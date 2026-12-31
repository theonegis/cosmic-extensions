#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
v=$(dpkg-query -W -f='${source:Version}' cosmic-workspaces)
[[ -n "$v" && "$v" == "$(dpkg-query -W -f='${Version}' cosmic-workspaces)" ]]
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2
mkdir -p build/native
cd build
archive="cosmic-workspaces_$v.tar.xz"
[[ -f "$archive" ]] || apt-get -o Acquire::Retries=2 source --only-source --download-only "cosmic-workspaces=$v"
if [[ "$v" == "$(cat ../version)" ]]; then
    sha=5e6f2c3a7de85c6bcd409d13106f6d0431d78fe92371dabde3253961ef471c2c
else
    sha=$(apt-cache showsrc --only-source cosmic-workspaces | awk -v name="$archive" '$3==name && length($1)==64 {print $1}' | sort -u)
fi
[[ "$sha" =~ ^[0-9a-f]{64}$ ]]
echo "$sha  $archive" | sha256sum -c -
# Some Pop!_OS installations have runtime libraries but no development symlinks.
lib="$PWD/native"
for pair in udev:1 gbm:1 input:10 drm:2; do
    name=lib${pair%:*}.so
    soname=$name.${pair#*:}
    path=$(cc -print-file-name="$soname")
    if [[ -f $path ]]; then ln -sf "$path" "$lib/$name"; fi
done
if ! pkg-config --exists libudev && [[ -f $lib/libudev.so ]]; then
    printf 'Name: libudev\nDescription: local libudev runtime\nVersion: 1\nLibs: -ludev\n' > "$lib/libudev.pc"
    export PKG_CONFIG_PATH="$lib${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
fi
export LIBRARY_PATH="$lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
src="cosmic-workspaces-$v"
mkdir -p "$src"
# Keep compilation artifacts, but never layer patches on an older source tree.
tmp=$(mktemp -d "$PWD/src-XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
tar -xf "$archive" --strip-components=1 -C "$tmp"
[[ $(cd "$tmp" && dpkg-parsechangelog -S Version) == "$v" ]]
[[ $(cd "$tmp" && dpkg-parsechangelog -S Source) == cosmic-workspaces ]]
export CARGO_TARGET_DIR="$PWD/$src/target"
root=$(dirname "$PWD")
cd "$tmp"
tar xf vendor.tar
for patch_file in icons.patch rounded-previews.patch; do
    patch --batch --forward --fuzz=0 -p1 < "$root/$patch_file"
done
cp "$root"/{desktop_info.rs,resolver.rs} src/
cargo build --release --frozen -j "${JOBS:-5}"
cargo test --release --frozen -j "${JOBS:-5}" desktop_info::tests
cd "$root"
python3 -B maintain.py verify "$v"
