# cosmic-switcher

COSMIC Wayland 桌面的应用和窗口切换器。两个模式共用一个进程，通过 D-Bus 接收快捷键。不会注册 Ctrl+Tab。

| 按键 | 行为 |
| --- | --- |
| Super+Tab | 按 Wayland app_id 分组，显示应用图标，选中该应用最近聚焦的窗口 |
| Alt+Tab | 跨显示器和工作区列出独立窗口，显示实时缩略图和窗口标题 |
| 加 Shift | 反向选择 |
| 左右方向键、Tab | 浮层打开时移动选择 |
| 松开对应修饰键、Enter 或点击 | 激活选中的窗口 |
| Esc | 取消 |

进程启动后记录焦点顺序。启动以前的历史无法还原，初次排序以当前焦点和合成器报告顺序为准。无 app_id 的窗口单独保留。只在窗口模式中请求可见条目的画面，捕获不可用时显示图标。浮层关闭时释放预览，程序不保存截图。

## 本机 DAM 接入

当前机器使用 Desktop Appearance Manager 和 input-remapper。安装前需已有匹配的 DAM 配置和启动脚本。下列命令在项目根目录执行。

- `make build` 构建本地版，`make release` 构建全量优化版。
- `make test` 运行 Rust 测试。`python3 -B scripts/test_dam.py` 在临时目录测试本机配置的合并和恢复。
- `make install` 首次安装用户服务，接入 DAM。已安装时无需再次执行。
- `make verify` 核对服务、DAM 清单与活动快捷键。
- `make restore` 还原安装前的两个启动脚本和两份快捷键配置，停用服务并移除安装的二进制。如果配置在安装后又有改动，会停止并提示备份位置，避免覆盖改动。

备份保存在 `~/.local/state/cosmic-switcher/backup-*`。程序在 `~/.local/bin/cosmic-switcher`，服务名为 `cosmic-switcher.service`。排查时使用 `journalctl --user -b -u cosmic-switcher.service`。

保留 DAM 要求的 dam-window-picker 路径，更新已安装的模板和启动脚本。F18 / XF86Launch9 循环应用，F16 / XF86Launch7 在 Super 松开时确认，F17 / XF86Launch8 走窗口模式。普通组合键也可用。原 dam-window.service 继续供手势使用。未修改 input-remapper 预设或 linux-config-tweak 仓库。重新部署旧版 DAM 可能覆盖接入文件，届时请核对配置。

## 独立使用

需要原生 COSMIC 会话、用户 D-Bus、Rust stable 1.93+、C 编译器、pkg-config、Wayland、xkbcommon、GBM、libinput 和 libudev 的开发库。首次编译需要网络。脚本会为部分只有运行库的 Pop!_OS 环境在 target/native 中补齐链接名。

普通 COSMIC 用户只需构建并在登录时无参数运行程序，在系统设置中把四个自定义快捷键绑定到以下命令，替换为实际绝对路径。无需运行 DAM 安装脚本。

| 组合键 | 命令 |
| --- | --- |
| Super+Tab | `cosmic-switcher --apps` |
| Super+Shift+Tab | `cosmic-switcher --apps --reverse` |
| Alt+Tab | `cosmic-switcher --windows` |
| Alt+Shift+Tab | `cosmic-switcher --windows --reverse` |

从终端预览时使用 `cosmic-switcher --windows --manual` 或 `cosmic-switcher --apps --mapped`，按 Esc 退出浮层。另一个终端可使用 `cosmic-switcher --cancel`。无参数启动的进程常驻，服务模式可使用 `systemctl --user restart cosmic-switcher.service` 重启。

## 来源

基于 [cosmic-ext-peek-switcher](https://github.com/KuriExMachina/cosmic-ext-peek-switcher/tree/dc99464) 和 [cosmic-workspaces-epoch](https://github.com/pop-os/cosmic-workspaces-epoch) 的 Wayland 捕获后端。图标切换参考 [cosmic-ext-app-switcher](https://github.com/j0rdiun/cosmic-ext-app-switcher) 的交互方式，在本项目中实现分组、排序与双模式切换。许可证为 GPL-3.0-only。
