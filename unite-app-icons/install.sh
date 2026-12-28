#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
[[ $EUID != 0 ]] || { echo '请以桌面用户身份安装'; exit 1; }
app="$HOME/.local/lib/unite-app-icons"
bin="$HOME/.local/bin/unite-app-icons"
drop="$HOME/.config/systemd/user/dam-scan.service.d"
if [[ -e "$bin" || -L "$bin" ]]; then
  [[ $(readlink -f "$bin") == "$app/unite.py" ]] || { echo "$bin 已被占用"; exit 1; }
fi
test -f "$HOME/.local/share/icons/Colloid/index.theme"
test -x /usr/bin/gtk-update-icon-cache
/usr/bin/python3 -IB -c 'import PIL.Image,ctypes;ctypes.CDLL("librsvg-2.so.2");ctypes.CDLL("libcairo.so.2")'
systemctl --user cat dam-scan.service >/dev/null
install -d "$app" "$HOME/.local/bin" "$drop"
install -m 644 normalize.py launchers.py "$app/"
install -m 755 unite.py "$app/"
if [[ ! -L "$bin" ]]; then ln -s "$app/unite.py" "$bin"; fi
install -m 644 60-unite-app-icons.conf "$drop/"
systemctl --user daemon-reload
"$bin" enable
systemctl --user is-active dam-scan.path dam-scan.timer || echo '自动适配依赖 DAM 的应用扫描任务，请检查维护页。'
