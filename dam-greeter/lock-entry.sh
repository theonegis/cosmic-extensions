#!/bin/bash
# Optional, user-only. Never replace a pre-existing executable or symlink.
set -euo pipefail
cd "$(dirname "$0")"
umask 077
[[ $EUID != 0 && $HOME == /* ]] || { echo '请用桌面用户执行。' >&2; exit 1; }
bin="$HOME/.local/bin"
entry="$bin/cosmic-greeter"
record="$HOME/.local/state/dam-lock-entry"
dam=/usr/local/lib/dam-greeter/dam-greeter
stock=/usr/bin/cosmic-greeter
owned() {
    [[ -f $entry && ! -L $entry && -O $entry && -f $record/entry.sha256 ]] &&
        [[ $(sha256sum < "$entry") == "$(cat "$record/entry.sha256")" ]]
}
case ${1:-} in
    --enable)
        [[ -x $stock && -x $dam && -x build/dam-lock-entry ]] && cmp -s build/dam-greeter "$dam" ||
            { echo '请先确认安装的 DAM 与已测试的 Release 构建一致。' >&2; exit 1; }
        if [[ -e $entry || -L $entry || -e $record || -L $record ]]; then
            echo '已有同名入口或安装记录，保留原文件。' >&2
            exit 1
        fi
        mkdir -p "$bin" "$(dirname "$record")"
        [[ -O $bin && ! -L $bin && -z $(find "$bin" -maxdepth 0 -perm /022 -print) ]] ||
            { echo '请检查用户 bin 目录的所有权和写入权限。' >&2; exit 1; }
        mkdir "$record"
        tmp=$(mktemp "$bin/.dam-lock-entry.XXXXXXXX")
        trap 'rm -f -- "$tmp"' EXIT
        install -m700 build/dam-lock-entry "$tmp"
        sha256sum "$stock" "$dam" > "$record/original.sha256"
        sha256sum < "$tmp" > "$record/entry.sha256"
        ln -T -- "$tmp" "$entry"
        echo '已添加用户锁屏入口，下次登录 COSMIC 生效。'
        ;;
    --upgrade)
        # The login frontend and user locker share the same installed executable.
        owned && cmp -s build/dam-lock-entry "$entry" &&
            [[ -O $record && ! -L $record && -f $record/original.sha256 &&
               ! -L $record/original.sha256 && -x build/dam-greeter && -x $stock &&
               $(head -n1 "$record/original.sha256") == "$(sha256sum "$stock")" ]] ||
            { echo '锁屏入口、校验记录或系统原版有变动，请先核对。' >&2; exit 1; }
        if ! cmp -s build/dam-greeter "$dam"; then
            sha256sum -c "$record/original.sha256"
            /usr/bin/sudo /usr/bin/python3 -I -B "$PWD/install.py" --upgrade
        fi
        cmp -s build/dam-greeter "$dam" ||
            { echo '安装结果与 Release 构建不符，未更新记录。' >&2; exit 1; }
        tmp=$(mktemp "$record/.checksums.XXXXXXXX")
        trap 'rm -f -- "$tmp"' EXIT
        head -n1 "$record/original.sha256" > "$tmp"
        sha256sum "$dam" >> "$tmp"
        sha256sum -c "$tmp"
        mv -T -- "$tmp" "$record/original.sha256"
        echo '登录与锁屏文件已核对。当前锁屏进程保持不变。测试关机画面前，请先注销并重新登录 COSMIC。'
        ;;
    --rollback)
        owned || { echo '入口缺失或已改变，未删除任何文件。' >&2; exit 1; }
        [[ -x $stock ]] || { echo '系统锁屏不可用，取消回退。' >&2; exit 1; }
        unlink "$entry"
        rm -- "$record/entry.sha256" "$record/original.sha256"
        rmdir "$record"
        echo '已恢复原有入口，下次登录 COSMIC 生效。'
        ;;
    --status)
        owned || { echo '未启用或用户入口与记录不符。'; exit 1; }
        echo "已启用 $entry"
        sha256sum -c "$record/original.sha256"
        ;;
    *) echo "用法: bash lock-entry.sh --enable | --upgrade | --status | --rollback" >&2; exit 2 ;;
esac
