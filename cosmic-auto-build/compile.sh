#!/bin/bash
set -euo pipefail
tar xf vendor.tar
if [[ $1 == cosmic-comp ]]; then
    # Keep missing development files local. Runtime libraries come from the OS.
    if ! pkg-config --exists libseat libdisplay-info gbm libinput libudev egl libdrm xkbcommon xcb wayland-client; then
        mkdir -p deps
        pushd deps >/dev/null
        if [[ ! -e .ready ]]; then
            apt-get download libseat-dev libdisplay-info-dev libgbm-dev libinput-dev libudev-dev libegl-dev libdrm-dev libxkbcommon-dev libxcb1-dev libwayland-dev libcap-dev libpipewire-0.3-dev libspa-0.2-dev
            for f in *.deb; do dpkg-deb -x "$f" .; done
            touch .ready
        fi
        d="$PWD/usr"
        lib="$d/lib/x86_64-linux-gnu"
        for f in "$lib"/*.so; do
            [[ -L "$f" ]] || continue
            target="/usr/lib/x86_64-linux-gnu/$(basename "$(readlink "$f")")"
            if [[ -e "$target" ]]; then ln -sf "$target" "$f"; fi
        done
        sed -i "s|^prefix=.*|prefix=$d|" "$lib"/pkgconfig/*.pc
        export PKG_CONFIG_PATH="$lib/pkgconfig" LIBRARY_PATH="$lib" CPATH="$d/include:$d/include/libdrm"
        popd >/dev/null
    fi
fi
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export CARGO_TARGET_DIR="$PWD/target"
if [[ $1 == cosmic-files-applet ]]; then
    cargo build --release --frozen -j3 -p cosmic-files-applet --bin cosmic-files-applet
else
    cargo build --release --frozen -j3 --bin "$1"
fi
