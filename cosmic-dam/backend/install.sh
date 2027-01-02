#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
source ./install-common.sh
[[ $EUID != 0 ]] || { echo '请用普通用户安装'; exit 1; }
[[ $HOME =~ ^/[a-zA-Z0-9_./+-]+$ ]] || { echo '用户路径含特殊字符'; exit 1; }
bin="$HOME/.local/bin"
base="$HOME/.local/lib/desktop-appearance-manager"
cfg="$HOME/.config/desktop-appearance-manager"
units="$HOME/.config/systemd/user"
apps="$HOME/.local/share/applications"
# Accept only known regular files. Never follow a local override.
previous_copy() {
 local path=$1 sum expected
 shift
 [[ -f "$path" && ! -L "$path" ]] || return 1
 sum=$(sha256sum < "$path") || return 1
 for expected in "$@"; do
   [[ ${sum%% *} != "$expected" ]] || return 0
 done
 return 1
}

display_guard() (
 local action=$1 helper="$base/display-ready" src=units/display-ready.conf
 local task dir file tmp
 local -a files=()
 if [[ -L $helper || -L $helper.sha256 || -e $helper || -e $helper.sha256 ]]; then
   if [[ ! -f $helper.sha256 || -L $helper.sha256 ]] || ! previous_copy "$helper" "$(<"$helper.sha256")"; then
     echo "保留本地程序，停止修改 $helper" >&2
     exit 1
   fi
 fi
 for task in cosmic-app-grid cosmic-search-light cosmic-switcher dam-window cosmic-desktop-widgets; do
   dir="$units/$task.service.d"
   file="$dir/60-dam-display-ready.conf"
   if [[ -L $dir || -L $file || ( -e $dir && ! -d $dir ) || ( -e $file && ! -f $file ) ]] ||
      { [[ -f $file ]] && ! cmp -s "$src" "$file"; }; then
     echo "保留本地配置，停止修改 $file" >&2
     exit 1
   fi
   files+=("$file")
 done
 if [[ $action == remove ]]; then
   for file in "${files[@]}"; do
     if [[ -f $file ]]; then
       rm -- "$file"
       rmdir -- "${file%/*}" 2>/dev/null || true
     fi
   done
   return 0
 fi
 mkdir -p "$base"
 tmp=$(mktemp -d "$base/.display-ready.XXXXXX")
 trap 'rm -rf -- "$tmp"' EXIT
 c++ -std=c++17 -Wall -Wextra -O2 -s display-ready.cpp -o "$tmp/display-ready"
 sha256sum < "$tmp/display-ready" | cut -d' ' -f1 > "$tmp/sum"
 mv -fT "$tmp/display-ready" "$helper"
 mv -fT "$tmp/sum" "$helper.sha256"
 for file in "${files[@]}"; do
   install -D -C -m644 "$src" "$file"
 done
)

case ${1:-} in
 --display-guard|--remove-display-guard)
   if [[ $1 == --display-guard ]]; then display_guard install; else display_guard remove; fi
   systemctl --user daemon-reload
   if [[ $1 == --remove-display-guard && -f $base/display-ready ]]; then
     rm -- "$base/display-ready" "$base/display-ready.sha256"
   fi
   exit ;;
esac

install_monitor() {
 local target="$bin/cosmic-monitor" src=maintenance/scripts/cosmic-monitor
 [[ -x /usr/bin/cosmic-monitor ]] || return 0
 if [[ -L $target || -e $target ]]; then
   [[ ! -L $target && -f $target ]] && cmp -s "$src" "$target" && return 0
   if ! previous_copy "$target" 885f0cdbf363be20314768b80a51c7dc8c9322bbecbee0e72a622fc782f24a27; then
     echo "保留已有入口 $target"
     return 0
   fi
 fi
 install -Dm755 "$src" "$target"
}
if [[ ${1:-} == --monitor-only ]]; then
 install_monitor
 exit
fi
if [[ ${1:-} == --hub-only ]]; then
    [[ -x "$base/desktop-appearance-manager" && -f "$base/dam/engine.py" ]] || { echo "请先安装 DAM"; exit 1; }
    install -C -m644 dam/{__main__,engine,ui,policy,system,input_memory,widgets,hub,shortcuts}.py "$base/dam/"
    install -C -m755 desktop-appearance-manager "$base/"
    "$bin/dam" hub tools >/dev/null
    exit
fi
mkdir -p "$base/dam" "$cfg" "$bin" "$units" "$apps"
for cmd in dam desktop-appearance-manager; do
 if [[ -e "$bin/$cmd" || -L "$bin/$cmd" ]]; then
   [[ $(readlink -f "$bin/$cmd") == "$base/desktop-appearance-manager" ]] || { echo "$bin/$cmd 已被占用"; exit 1; }
 fi
done
install -C -m755 desktop-appearance-manager "$base/"
install -C -m644 dam/*.py "$base/dam/"
install -m644 profile.toml "$base/"
install -d -m755 "$base/policy"
for asset in policy/*; do
 if [[ $asset == policy/qq.conf || $asset == policy/wemeet.conf ]]; then
   python3 -B -m dam.app_fonts "$asset" > "$base/$asset"
 else
   install -m644 "$asset" "$base/policy/"
 fi
done
state="$HOME/.local/state/desktop-appearance-manager"
mkdir -p "$state/alerts" "$state/resources"
chmod 700 "$state/alerts" "$state/resources"
for name in Colloid Colloid-Light Colloid-Dark; do
 if [[ ! -e "$state/resources/$name" && -f "$HOME/.local/share/icons/$name/index.theme" ]]; then
   rsync -rlt "$HOME/.local/share/icons/$name/" "$state/resources/$name/"
 fi
done
if [[ -d "$HOME/.zim" && ! -e "$state/resources/zim" ]]; then
 rsync -rlt --exclude=.git "$HOME/.zim/" "$state/resources/zim/"
fi
display_guard install
./switch/build "$base/previous-window.new"
mv "$base/previous-window.new" "$base/previous-window"
# Install templates together. Only new tasks inherit first-install defaults.
activate=()
initial=()
for src in units/dam-*.{path,timer,service}; do
 file=${src##*/}
 dst="$units/$file"
 [[ ! -L "$dst" ]] || continue
 job=${file%.*}
 if [[ $file == *.path || $file == dam-window.service ]] && new_task "$job"; then
   case "$file" in
     dam-window.service|dam-packages.path|dam-report.path) activate+=("$file") ;;
     dam-performance.path|dam-policy@*.path|dam-audit@*.path|dam-scan.path|dam-caps.path|dam-keyboards.path)
       if [[ $job != dam-caps || -f "$HOME/.config/input-remapper-2/presets/AT Translated Set 2 keyboard/Caps-WowType.json" ]]; then
         activate+=("$file" "$job.timer")
         [[ $job == dam-performance ]] || initial+=("$job.service")
       fi ;;
   esac
 fi
 install -C -m644 "$src" "$dst"
done
if [[ ! -e "$cfg/profile.toml" ]]; then
    install -m600 profile.toml "$cfg/"
    if [[ -f "$HOME/.local/share/icons/Colloid-Tabler/index.theme" ]]; then
        sed -i 's/^icons = "Colloid"$/icons = "Colloid-Tabler"/' "$cfg/profile.toml"
    fi
fi
if [[ ! -e "$cfg/shortcuts.ron" ]]; then install -m600 shortcuts.ron "$cfg/"; fi
install_monitor
# Upgrade only the original save-only wrapper, including its recovery copy.
for wrapper in "$bin/cosmic-quickshot" "$base/helpers/.local/bin/cosmic-quickshot"; do
 if previous_copy "$wrapper" 121eb8cceb51f7cf283bf42a14568081685fc032cdc69e02cad1122b06634648; then
   install -m "$(stat -c %a "$wrapper")" maintenance/scripts/cosmic-quickshot "$wrapper"
 fi
done
# Only upgrade managed copies of the WeChat maintenance script.
repair="$HOME/.local/lib/desktop-repair"
if [[ -d "$repair" && ! -L "$repair" && -f "$repair/maintain" && ! -L "$repair/maintain" ]]; then
  src=maintenance/scripts/desktop-repair/maintain
  if cmp -s "$src" "$repair/maintain" || previous_copy "$repair/maintain" \
      65b2752df0682c53595920bcc9ff629d89fdc99d4b85202dcfebf82729b83e9b \
      59dd00895f97562c00a0f829b03bd45e621c7f66e92dc40e635946cb4ba77a73 \
      f4c432a8472ea75c6cb02f2c597e0fa335fbbdb089c8a602aa7a66a31b2d7575 \
      22901e65d23166c9bd8efb0877328065d0fa6d68742f20ec301e656188f0872c \
      b13cd11e8ea8cc1979a9e814b6117cc7c21ea91e39861a66fba51761266f356b \
      4bb4e7fb8461b251a7115bcfc3f408b96e516503740304548cb7818aafe312f1; then
    if [[ -f "$repair/wechat.conf" && ! -L "$repair/wechat.conf" ]]; then
      old=$(sed "s|$HOME|@HOME@|g" "$repair/wechat.conf" | sha256sum | cut -d' ' -f1)
      if [[ $old == 932abebd9fc98526bf8beb038519fdfe6589b9631ad51dcfc96a8bb8deda4255 ]] ||
         grep -Fq '<!-- DAM private aliases -->' "$repair/wechat.conf"; then
        tmp=$(mktemp "$repair/.upgrade-XXXXXXXX")
        python3 -B -m dam.app_fonts maintenance/scripts/desktop-repair/wechat.conf | sed "s|@HOME@|$HOME|g" > "$tmp"
        if cmp -s "$tmp" "$repair/wechat.conf"; then unlink "$tmp"; else mv -fT "$tmp" "$repair/wechat.conf"; fi
      fi
    fi
    if ! cmp -s "$src" "$repair/maintain"; then
      tmp=$(mktemp "$repair/.upgrade-XXXXXXXX")
      install -m "$(stat -c %a "$repair/maintain")" "$src" "$tmp"
      mv -fT "$tmp" "$repair/maintain"
    fi
  else
    echo "保留本机维护脚本 $repair/maintain" >&2
  fi
fi
# Upgrade the known native backend and matching recovery copy together.
# DAM's dependency repair rebuilds from the installed shot.c.
shot_dir="$HOME/.local/lib/cosmic-quickshot"
shot="$shot_dir/cosmic-quickshot"
saved="$base/helpers/.local/lib/cosmic-quickshot/cosmic-quickshot"
focus_shot=f3ee6ba834dc84c20d484e14b98bc0b555c42576b241f73b0e30cc00fb89736e
old_shot=3a4b327a4d99b46b27ec808b36711a54cdd3c6554d993e1b1fb85fbae9fd4460
workspace_shot=fcf2131d9c231aef158b9390bc585150ef97c0f25d805d543ca4c51552e9d32e
if [[ ! -L "$shot_dir" ]] && previous_copy "$shot" "$old_shot" "$workspace_shot" "$focus_shot" &&
   previous_copy "$shot_dir/shot.c" 452ad11f1dddd66aaadcf58175291d8cb697706ffe0d92eba5f58cf7070acf99 \
       20631b0a19a992d473dbbbadf5d833e523dafabd7134786d44abca0d79233800 e4bad3e457589d6e56bf3a442f68e7f198923ebc8f2aa10e046dae0985084b75; then
 (
   tmp=$(mktemp -d "$shot_dir/.upgrade-XXXXXXXX")
   trap 'rm -rf -- "$tmp"' EXIT
   ./switch/build "$tmp/cosmic-quickshot" "$PWD/switch/shot.c"
   install -m644 switch/shot.c "$tmp/shot.c"
   if previous_copy "$saved" "$old_shot" "$workspace_shot" "$focus_shot"; then
     install -m700 "$tmp/cosmic-quickshot" "$saved"
   fi
   mv -fT "$tmp/shot.c" "$shot_dir/shot.c"
   mv -fT "$tmp/cosmic-quickshot" "$shot"
 )
fi
# Save the installed wrapper and its local capture backend for recovery.
for rel in .local/bin/cosmic-quickshot .local/lib/cosmic-quickshot/cosmic-quickshot; do
 if [[ -f "$HOME/$rel" && -x "$HOME/$rel" && ! -L "$HOME/$rel" && ! -e "$base/helpers/$rel" && ! -L "$base/helpers/$rel" ]]; then
   install -Dm700 "$HOME/$rel" "$base/helpers/$rel"
 fi
done
for cmd in dam desktop-appearance-manager;do ln -sfn "$base/desktop-appearance-manager" "$bin/$cmd";done
if [[ ! -x "$base/dam-gui" || ! -e "$apps/local.cosmic.Appearance.desktop" ]]; then
    sed "s|@HOME@|$HOME|g" local.cosmic.Appearance.desktop >"$apps/local.cosmic.Appearance.desktop"
fi
desktop-file-validate "$apps/local.cosmic.Appearance.desktop"
for builder in cosmic-local-build@ desktop-repair@; do
  install -Dm644 units/cosmic-local-build@.service.d/dam-report.conf "$units/$builder.service.d/dam-report.conf"
done
# Keep older locally installed theme variants intact. Only splice into known scripts.
python3 -B -m dam.icon_resources
# Upgrade the existing Fcitx entry point only. Preserve custom launch commands
# and a previously paused build task.
wps_unit=cosmic-local-build@fcitx-wps
new_wps=false
launcher="$HOME/.local/lib/wps-fcitx5/fcitx5-wps"
wps_ime="${LINUX_CONFIG_TWEAK:-$PWD/../../../linux-config-tweak}/wps-office/ime"
if [[ -f "$wps_ime/fcitx5-wps" && -f "$wps_ime/candidates.cpp" && -f "$wps_ime/wpscandidate.conf" && -f "$wps_ime/build-candidates" &&
      -x "$launcher" && ! -L "$launcher" ]] &&
   { cmp -s "$launcher" "$wps_ime"/fcitx5-wps ||
     previous_copy "$launcher" \
      edba4f63ffbdf21d4191295aa921e1393b32d902d36033c8a8dc0605408a4f43 \
      3c08d90feff9e6861b8e01a1b4c6231b4322f9748f4e7d268d950aa241f6a5fa \
      7e7c294b412213990448f1b47f5ff7428119c735af8f2faf8859b75ce1d6cc86 \
      00693bba4220824b2683fd0d7361c25bbd5216149513b01f5f9631485db071c8; }; then
 integration="${launcher%/*}/integration.conf"
 recipe=maintenance/scripts/cosmic-wowtype-settings/integration.conf
 if [[ ! -L $integration ]] && { [[ ! -e $integration ]] ||
    previous_copy "$integration" 50fd9095ec9466e201b00162a02bfb9b42d2a56c3137e7b0e5bbdf073c353bcd; }; then
   install -m644 "$recipe" "$integration"
 fi
 if ! cmp -s "$launcher" "$wps_ime/fcitx5-wps"; then
   tmp=$(mktemp "${launcher%/*}/.upgrade-XXXXXXXX")
   install -m755 "$wps_ime/fcitx5-wps" "$tmp"
   mv -fT "$tmp" "$launcher"
 fi
 if new_task "$wps_unit"; then new_wps=true; fi
 install -m644 "$wps_ime"/{candidates.cpp,wpscandidate.conf} "${launcher%/*}/"
 install -m755 "$wps_ime"/build-candidates "${launcher%/*}/"
 for suffix in path service; do
   [[ -L "$units/$wps_unit.$suffix" ]] || install -C -m644 "units/$wps_unit.$suffix" "$units/"
 done
fi
if previous_copy "$units/cosmic-wowtype-settings.path" 0c8684e2759a3f2bfe0c8c688253a2b8cf0f3bf2182524e94b48df129036a62b; then
  install -m644 maintenance/systemd/cosmic-wowtype-settings.path "$units/"
fi
# Only upgrade the four stock external watcher templates, never replace custom paths.
for f in maintenance/systemd/*.path; do
  dst="$units/${f##*/}"
  if [[ -f "$dst" && ! -L "$dst" ]] && ! cmp -s "$f" "$dst" &&
      { sed 's|^PathChanged=%h/.local/state/desktop-appearance-manager/packages/.*|PathChanged=/var/lib/dpkg/status|' "$f" | cmp -s - "$dst" ||
        sed -E 's#packages/(icons|wowtype)$#packages/general#' "$f" | cmp -s - "$dst"; }; then
    install -m644 "$f" "$dst"
  fi
done
# The client installer also supplies the common timer and reloads all units.
bash ./install-clients.sh
"$bin/dam" seed-events
for key in shortcuts dwt; do
  if [[ ! -L "$units/dam-$key.path" && ! -L "$units/dam-$key.service" ]] && systemctl --user is-enabled --quiet "dam-$key.timer"; then
    systemctl --user enable --now "dam-$key.path"
    systemctl --user disable --now "dam-$key.timer"
  fi
done
systemctl --user try-restart 'cosmic-local-build@*.path' 'desktop-repair@*.path' \
    'dam-policy@*.path' 'dam-audit@*.path' dam-performance.path dam-scan.path
for unit in cosmic-colloid-icons cosmic-wowtype-settings; do
  if [[ -e "$units/$unit.path" ]]; then systemctl --user try-restart "$unit.path"; fi
done
if "$new_wps"; then
 systemctl --user enable --now "$wps_unit".{path,timer}
 systemctl --user start --no-block "$wps_unit.service"
fi
python3 -B -m dam.input_memory
if (( ${#activate[@]} )); then
 systemctl --user enable --now "${activate[@]}"
fi
if (( ${#initial[@]} )); then
 systemctl --user start "${initial[@]}"
fi
"$bin/dam" tasks
