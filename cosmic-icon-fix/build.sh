#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
v=$(cat version)
[[ $(dpkg-query -W -f='${Version}' cosmic-workspaces) == "$v" ]] || { echo "需要 cosmic-workspaces $v" >&2; exit 1; }
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2
mkdir -p build/native
cd build
archive="cosmic-workspaces_$v.tar.xz"
[[ -f "$archive" ]] || apt-get source --download-only "cosmic-workspaces=$v"
echo "5e6f2c3a7de85c6bcd409d13106f6d0431d78fe92371dabde3253961ef471c2c  $archive" | sha256sum -c -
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
if [[ ! -f $src/vendor.tar ]]; then
    mkdir -p "$src"
    tar -xf "$archive" --strip-components=1 -C "$src"
fi
cd "$src"
[[ -d vendor ]] || tar xf vendor.tar
if ! patch --force --dry-run -R -p1 < ../../icons.patch >/dev/null; then
    patch --batch --forward -p1 < ../../icons.patch
fi
for file in desktop_info.rs resolver.rs; do
    cmp -s "../../$file" "src/$file" || cp "../../$file" src/
done
cargo build --release --frozen -j "${JOBS:-5}"
cargo test --release --frozen -j "${JOBS:-5}" desktop_info::tests
