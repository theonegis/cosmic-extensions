# COSMIC Files 空格预览

本地适配 Pop!_OS 26.04 的 cosmic-files 1.12.0~1797976563~26.04~667f859 和 [Magnetar Peek 2.5.4](https://github.com/Magnetar-OS/peek/releases/tag/v2.5.4)。preview.patch 来自 Peek 的 contrib 目录，按发行版 Cargo.lock 调整到 zbus 6.5.0。unified.patch 将空格键独立绑定到 Peek，图片、文本、PDF 和压缩包均通过 org.gnome.NautilusPreviewer2.ShowFile 预览。多选时按当前排序取第一个有本地路径的选中项。Ctrl+Space 仍可打开详情侧栏，菜单中仍可使用原生画廊。

在本机依次运行以下命令即可重新构建和安装。

```sh
./prepare.sh
./build.sh
./install-peek.sh
./install-files.sh
```

依赖 APT 源码索引、Rust stable、pkg-config、GLib 和 xkbcommon 开发包。Peek 使用已校验的官方 amd64 包，只安装预览程序及其桌面资源。通过用户 D-Bus 服务按需激活，未安装额外缩略图程序或开机自启项。其他使用同一 D-Bus 接口的应用也可调用 Peek。

从应用菜单或 Super+E 打开新窗口。旧进程保留原有行为。系统 cosmic-files 软件包升级后，用户启动脚本回退到 /usr/bin/cosmic-files，需要重新检查补丁并更新版本。直接运行 /usr/bin/cosmic-files 可临时使用系统版本。

## 验证

`./verify.sh` 在独立 Xvfb、COSMIC 合成器及私有 D-Bus 中测试 PNG、文本、PDF 和 ZIP 的空格键预览和关闭。测试使用相邻 blur-app-shell 项目的 Xvfb 和系统示例 PDF，输出在临时目录。仅供本机开发使用。

## 回退

移走 ~/.local/bin/cosmic-files 即可恢复系统入口。若还要卸载 Peek，移走 ~/.local/share/dbus-1/services/org.gnome.NautilusPreviewer.service、~/.local/bin/magnetar-peek 以及 install-peek.sh 列出的同名桌面资源，重新登录后生效。
