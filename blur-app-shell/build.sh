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
# Always apply the selected patches to the pristine package sources.
# Keep only dependencies and Cargo output between builds.
src=$(mktemp -d "$PWD/src.XXXXXXXX")
trap 'rm -rf -- "$src"' EXIT
tar -xf "$archive" --strip-components=1 -C "$src"
export CARGO_TARGET_DIR="$PWD/cosmic-comp-$version/target"
cache="$PWD/cosmic-comp-$version"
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
if [[ -d "$cache/vendor" && -f "$cache/.cargo/config.toml" ]]; then
    cp -a "$cache/.cargo" .
    ln -s "$cache/vendor" vendor
else
    tar xf vendor.tar
fi
for name in cosmic-comp title-font wechat-dialog client-frames; do
    patch --batch --forward -F0 -p1 < "../../$name.patch"
done
if [[ ${WINDOW_STATE:-0} == 1 ]]; then
    patch --batch --forward -F0 -p1 < ../../../cosmic-window-state/window-state.patch
fi
patch --batch --forward -F0 -p1 < ../../../cosmic-window-state/snap-size.patch
patch --batch --forward -F0 -p1 < ../../workspace-cube.patch
if [[ ${PANEL_BLUR:-auto} == 1 ]] || { [[ ${PANEL_BLUR:-auto} == auto ]] &&
    PYTHONPATH=../../../cosmic-auto-build python3 -B -c 'import maintain; exit(not maintain.custom_layers())'; }; then
    patch --batch --forward -F0 -p1 < ../../panel-blur.patch
fi
export RUSTUP_TOOLCHAIN=stable CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --release --frozen -j "${JOBS:-5}"
"$CARGO_TARGET_DIR/release/cosmic-comp" --version
install -m755 "$CARGO_TARGET_DIR/release/cosmic-comp" ../cosmic-comp
