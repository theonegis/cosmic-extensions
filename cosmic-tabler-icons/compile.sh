#!/bin/bash
set -eu
cd "$(dirname "$0")/build/cosmic-applets-src"
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0
system_lib="/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
if ! pkg-config --exists libudev; then
    (cd ..; apt-get download libudev-dev; dpkg-deb -x libudev-dev_*.deb deps)
    dep=$(realpath "../deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)")
    ln -sf "/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)/libudev.so.1" "$dep/libudev.so"
    export PKG_CONFIG_PATH="$dep/pkgconfig" LIBRARY_PATH="$dep"
fi
if [[ ! -e "$system_lib/libinput.so" ]]; then
    # input-sys only needs the libinput10 ABI. Never install a system symlink.
    test -r "$system_lib/libinput.so.10"
    mkdir -p ../link
    ln -sf "$system_lib/libinput.so.10" ../link/libinput.so
    export LIBRARY_PATH="$(realpath ../link)${LIBRARY_PATH:+:$LIBRARY_PATH}"
fi
cargo build --release --frozen -j"${JOBS:-3}" -p cosmic-applets --bin cosmic-applets
