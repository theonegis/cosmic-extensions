#!/bin/bash
# Xvfb, clean environment and private buses without host service activation.
set -euo pipefail
root=$(mktemp -d /tmp/dam-native-test-XXXXXX)
trap 'rm -rf -- "$root"' EXIT
mkdir -m700 "$root/run"
# Avoid activation of desktop portals and other host services on the test buses.
cat > "$root/bus.conf" <<'BUS'
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow own="*"/>
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
  </policy>
</busconfig>
BUS
tools="$PWD/../blur-app-shell/build/deps/usr"
env -i TEST_THEME="${TEST_THEME:-light}" HOME="$root" XDG_RUNTIME_DIR="$root/run" XDG_CONFIG_HOME="$root/config" \
  PATH="$tools/bin:/usr/bin:/bin" LANG=zh_CN.UTF-8 GIO_USE_VFS=local GTK_USE_PORTAL=0 \
  LD_LIBRARY_PATH="$tools/lib/x86_64-linux-gnu" \
  DBUS_SYSTEM_BUS_ADDRESS="unix:path=$root/no-system-bus" NO_AT_BRIDGE=1 \
  COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$root/bus.conf" -- bash "$1" --nested
