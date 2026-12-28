#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
version='0.1~1798052684~26.04~2b5c481'
if [[ $(dpkg-query -W -f='${Version}' cosmic-comp) != "$version" ]]; then
    echo "当前 cosmic-comp 版本与补丁不匹配，需要先移植补丁。" >&2
    exit 1
fi
mkdir -p build
cd build
archive="cosmic-comp_${version}.tar.xz"
if [[ ! -f "$archive" ]]; then
    apt-get source --download-only "cosmic-comp=$version"
fi
echo "c1b98a86e502508d92d8eb4d6853fe53ec74343000b93d5603c54e9336ad5329  $archive" | sha256sum -c -
src="cosmic-comp-$version"
if [[ ! -d "$src" ]]; then
    mkdir -p "$src"
    tar -xf "$archive" --strip-components=1 -C "$src"
fi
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
cd "$src"
if [[ ! -e .cargo/config.toml ]]; then tar xf vendor.tar; fi
if ! patch --force --dry-run -R -p1 < ../../cosmic-comp.patch >/dev/null; then
    patch --batch --forward -p1 < ../../cosmic-comp.patch
fi
if ! patch --force --dry-run -R -p1 < ../../title-font.patch >/dev/null; then
    patch --batch --forward -p1 < ../../title-font.patch
fi
if ! patch --force --dry-run -R -p1 < ../../client-frames.patch >/dev/null; then
    if ! patch --force --dry-run -R -p1 < ../../wechat-dialog.patch >/dev/null; then
        patch --batch --forward -p1 < ../../wechat-dialog.patch
    fi
    patch --batch --forward -p1 < ../../client-frames.patch
fi
if ! patch --force --dry-run -R -p1 < ../../panel-blur.patch >/dev/null; then
    patch --batch --forward -F0 -p1 < ../../panel-blur.patch
fi
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --release --frozen -j "${JOBS:-5}"
target/release/cosmic-comp --version
install -m755 target/release/cosmic-comp ../cosmic-comp
