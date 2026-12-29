# COSMIC Files 空格预览与默认应用

本地适配 Pop!_OS 26.04 的 cosmic-files 1.12.0~1797976563~26.04~667f859 和 [Magnetar Peek 2.5.4](https://github.com/Magnetar-OS/peek/releases/tag/v2.5.4)。preview.patch 来自 Peek 的 contrib 目录，按发行版 Cargo.lock 调整到 zbus 6.5.0。unified.patch 将空格键独立绑定到 Peek，图片、文本、PDF 和压缩包均通过 org.gnome.NautilusPreviewer2.ShowFile 预览。多选时按当前排序取第一个有本地路径的选中项。Ctrl+Space 仍可打开详情侧栏，菜单中仍可使用原生画廊。

## 按文件类型打开

`default-open.patch` 让文件管理器和桌面图标使用同一套打开逻辑。双击、回车或选择“打开”时，按实际识别的 MIME 类型向 GIO 查询当前默认应用，使用 GIO 启动并传入文件。没有可用处理程序或启动调用失败时，显示“打开方式”。不会依次启动候选应用。右键“打开方式”仍可手动指定其他程序。

压缩包也遵循默认应用设置，解压可用右键菜单。文件夹、桌面启动项和可执行文件保留原行为。此补丁不改写文件关联。可用 `gio mime application/pdf` 检查某个类型的系统默认值。

## 桌面图标

桌面从每台显示器的可用区域右上角开始排列，先向下，满一列再向左。保留 COSMIC 的排序、图标大小和间距设置。左侧不设固定禁放区，图标增多时仍会向左延伸。

文件名平时用透明背景、白字和向下偏移一个逻辑像素的暗影。悬停和选中时沿用系统高亮。改动位于独立的 `desktop.patch`，文件管理器和文件选择器继续使用原来的布局与文字样式。

选中桌面文件或文件夹后，按空格或 F2 重命名，按 Enter 打开。重命名框打开时会选中扩展名前的名称。按 Home 可以在原名前追加前缀，输入框内的空格按普通字符处理，Enter 确认，Esc 取消。COSMIC Files 窗口保留空格预览。

独立的 `rename-dialog.patch` 处理窗口记忆与焦点兼容。桌面重命名框沿用 COSMIC 的浮动对话框规则，单独使用 `com.system76.CosmicFilesDialog.Rename`，避免套用文件选择器保存的宽高。对话框按内容自适应，窗口创建完毕后才设置输入焦点和选区。无需清空已有的窗口记录。

## 安装

普通窗口和桌面图标使用独立源码目录。桌面无需应用 Peek 补丁。独立安装时依次运行以下命令。已接入自动维护时，请按 [DAM 自动维护](../cosmic-auto-build/) 的说明同步补丁。

```sh
./prepare.sh
./build.sh
./install-peek.sh
./install-files.sh
```

依赖 APT 源码索引、Rust stable、pkg-config、GLib 和 xkbcommon 开发包。Peek 使用已校验的官方 amd64 包，只安装预览程序及其桌面资源。通过用户 D-Bus 服务按需激活，未安装额外缩略图程序或开机自启项。其他使用同一 D-Bus 接口的应用也可调用 Peek。

从应用菜单或 Super+E 打开新窗口。旧进程保留原有行为。接入 [DAM 自动维护](../cosmic-auto-build/) 后，系统升级会触发重建，完成前或失败时使用系统版。独立安装仍需手动移植。直接运行 /usr/bin/cosmic-files 可临时使用系统版本。

## 验证

`./test-default.sh` 和 `./test-default.sh --desktop` 分别在虚拟桌面测试文件管理器和桌面图标。临时注册两个模拟程序，验证打开顺序、不同格式、中文路径、默认值动态切换和回车打开。测试生成的 after.png 可用于检查未知格式的选择框。桌面测试还会模拟已保存的文件选择器尺寸，比较重命名框的实际大小和内容请求，验证按键、文件名与内容。用 `TEST_COMP="$HOME/.local/lib/blur-app-shell/cosmic-comp" ./test-default.sh --desktop` 可在带有窗口记忆的合成器中验证。

`./verify.sh` 在独立 Xvfb、COSMIC 合成器及私有 D-Bus 中测试 PNG、文本、PDF 和 ZIP 的空格键预览和关闭。测试使用相邻 blur-app-shell 项目的 Xvfb 和系统示例 PDF，输出在临时目录。仅供本机开发使用。

## 回退

移走 `~/.local/bin/cosmic-files` 与 `~/.local/bin/cosmic-files-applet`，重新登录可恢复系统入口。若还要卸载 Peek，移走 ~/.local/share/dbus-1/services/org.gnome.NautilusPreviewer.service、~/.local/bin/magnetar-peek 以及 install-peek.sh 列出的同名桌面资源，重新登录后生效。
