#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
base="$HOME/.local/lib/cosmic-icon-fix"
entry="$HOME/.local/bin/cosmic-workspaces"
legacy="$HOME/.local/lib/cosmic-workspaces-icons"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
old_flag="$config/disable-cosmic-workspaces-icons"
flag="$config/disable-cosmic-icon-fix"

migrate() {
    # Only replace the exact launcher distributed under the old name.
    [[ -f $entry && ! -L $entry && -d $legacy && ! -L $legacy &&
       ! -e $base && ! -L $base && -x $legacy/cosmic-workspaces && -f $legacy/version ]] ||
        { echo "旧安装不完整或新目录已存在，未覆盖。" >&2; exit 1; }
    [[ $(sha256sum < "$entry" | cut -d' ' -f1) == dfda27df91f664f3c1e5f799f6ddfbd931ac76fce9fd1dc86dcd66faff93d659 ]] ||
        { echo "旧启动器已修改，保留原文件。" >&2; exit 1; }
    if [[ -L $old_flag || ( -e $old_flag && ! -f $old_flag ) ]]; then
        echo "旧停用标记不是常规文件，未迁移。" >&2
        exit 1
    fi
    local tmp moved_flag=false
    tmp=$(mktemp "$entry.XXXXXX")
    install -m755 launcher "$tmp"
    cmp launcher "$tmp"
    if [[ -f $old_flag && ! -L $old_flag && ! -e $flag && ! -L $flag ]]; then
        mv -T "$old_flag" "$flag"
        moved_flag=true
    fi
    if mv -T "$legacy" "$base"; then
        if mv -Tf "$tmp" "$entry"; then return 0; fi
        mv -T "$base" "$legacy"
    fi
    if $moved_flag; then mv -T "$flag" "$old_flag"; fi
    exit 1
}

if [[ ${1:-} == --migrate ]]; then
    if [[ ! -d $base ]] || ! cmp -s launcher "$entry"; then migrate; fi
    exit 0
fi
if [[ -L $entry ]] || { [[ -e $entry ]] && ! cmp -s launcher "$entry"; }; then
    echo "已有其他工作区启动脚本，保留原文件并停止安装。" >&2
    exit 1
fi
case ${1:-} in
    --remove)
        if [[ -f $entry ]]; then
            mkdir -p "$base"
            mv -Tf "$entry" "$base/launcher.disabled"
        fi
        exit 0 ;;
    "") ;;
    *) exit 2 ;;
esac
v=$(cat version)
[[ $(dpkg-query -W -f='${Version}' cosmic-workspaces) == "$v" ]]
src="build/cosmic-workspaces-$v/target/release/cosmic-workspaces"
[[ -x "$src" && -x /usr/bin/cosmic-workspaces ]]
mkdir -p "$base" "$(dirname "$entry")"
replace() {
    local tmp
    tmp=$(mktemp "$2.XXXXXX")
    install -m "$3" "$1" "$tmp"
    cmp "$tmp" "$1"
    mv -Tf "$tmp" "$2"
}
replace "$src" "$base/cosmic-workspaces" 755
replace version "$base/version" 644
replace launcher "$entry" 755
