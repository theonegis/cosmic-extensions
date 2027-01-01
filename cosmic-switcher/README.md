# cosmic-switcher

COSMIC Wayland 桌面的应用和窗口切换器。两个模式共用一个进程，通过 D-Bus 接收快捷键。不会注册 Ctrl+Tab。

应用列表和窗口预览共用[统一图标解析代码](../cosmic-icon-fix/resolver.rs)。构建时请保留同级的 `cosmic-icon-fix` 目录。每次打开时在后台刷新当前主题和用户启动项，支持 Unite App Icons。

| 按键 | 行为 |
| --- | --- |
| Super+Tab | 按 Wayland app_id 分组，单行显示大图标，在选中图标下显示应用名。激活该应用最近聚焦的窗口 |
| Alt+Tab | 跨显示器和工作区列出独立窗口，标题和图标位于实时缩略图上方。随屏幕和窗口数排成一行或两行，每页最多八个窗口 |
| 加 Shift | 反向选择 |
| 左右方向键、Tab | 浮层打开时移动选择 |
| 松开对应修饰键、Enter 或点击 | 激活选中的窗口 |
| Esc | 取消 |

快按和长按使用同一个界面。松开修饰键立即请求激活目标，快按时浮层从首次绘制起至少保留约 210 毫秒，期间不再接收键盘和鼠标输入。Alt+Tab 会给稍晚到达的缩略图留出显示时间，最迟在首帧后约 360 毫秒收起。长按超过这段时间后松手直接关闭。连续快按会更新选择和计时，Esc 在确认前取消切换。Enter 和点击直接确认。

Alt+Tab 中每个窗口都有同样大小的 16∶9 圆角底板。预览图按窗口原始宽高比居中缩放，在四边至少留出 8 个逻辑像素的前提下尽量放大，竖屏和超宽窗口都能完整显示。抓取画面前后底板大小保持不变。

进程启动后记录焦点顺序。启动以前的历史无法还原，初次排序以当前焦点和合成器报告顺序为准。无 app_id 的窗口单独保留。只在窗口模式中请求可见条目的画面，捕获不可用时显示图标。浮层关闭时释放预览，程序不保存截图。

两种模式共用 `layer:cosmic-switcher`，默认底板不透明度 88%。在 DAM 的「常驻功能 → 面板磨砂」调整开关和不透明度。每次打开时读取，磨砂强度跟随系统。窗口预览保持清晰。

常驻进程同时处理[最大化状态记忆](../cosmic-window-state/)，无需额外服务。

## 本机 DAM 接入

当前机器使用支持 ALT_HOLD 的 Desktop Appearance Manager 和 input-remapper。安装前需已有匹配的 DAM 配置和启动脚本。下列命令在项目根目录执行。

- `make build` 构建本地版，`make release` 构建本机使用的 Release 版。本机使用 `CARGO_PROFILE_RELEASE_OPT_LEVEL=1 ./scripts/build build --release --locked --no-default-features`，用 tiny-skia 绘制底板与图标，窗口预览仍走 Wayland 子表面。
- `make test` 运行 Rust 测试。`python3 -B scripts/test_dam.py` 在临时目录测试本机配置的合并和恢复。
- `make install` 首次安装用户服务，接入 DAM。已安装时无需再次执行。
- 已安装时，运行 `make update` 构建并升级 Release 程序。仅替换程序和恢复清单中的对应校验值，保留快捷键与初始备份。服务验证失败时恢复上一个版本。
- `make verify` 核对服务、程序校验值、DAM 清单与活动快捷键。
- `make restore` 还原两份快捷键配置，并恢复安装前的启动脚本。首次安装前没有脚本时会移除新建的入口，停用服务并移除安装的二进制。如果配置在安装后又有改动，会停止并提示备份位置，避免覆盖改动。

备份保存在 `~/.local/state/cosmic-switcher/backup-*`。程序在 `~/.local/bin/cosmic-switcher`，服务名为 `cosmic-switcher.service`。排查时使用 `journalctl --user -b -u cosmic-switcher.service`。

保留 DAM 要求的 dam-window-picker 路径，更新已安装的模板和启动脚本。F18 / XF86Launch9 循环应用，F16 / XF86Launch7 在 Super 松开时确认，F17 / XF86Launch8 进入或轮换窗口预览，F15 / XF86Launch6 在左 Alt 实际松开时确认。两种模式的确认信号互相独立。按住左 Alt 时，即使焦点变化导致 Wayland 报告 Alt 未按下，预览也会保持打开。普通组合键也可用。[DAM](../cosmic-dam/backend/) 的 `switcher` 管理此服务，`dam tasks` 查看状态，`dam logs switcher` 查看日志。四指横滑由独立的 `window` 服务处理，仅在当前工作区切换。三指拖动和五指捏合由 `drag` 任务维护。DAM 会同步内置键盘预设和受管理的外接键盘映射。右 Alt 保留原用途。重新部署旧版 DAM 可能覆盖接入文件，届时请核对配置。

### 回归测试

在打开至少两个窗口的 COSMIC 会话中运行 `python3 scripts/test_alt.py target/release/cosmic-switcher data`，测试 Alt 状态为空时预览保持、反向切换与独立确认。运行 `python3 scripts/test_preview.py target/release/cosmic-switcher 10` 反复检查预览帧。运行 `python3 scripts/test_tap.py target/release/cosmic-switcher` 检查两种模式从提交首个 Wayland 缓冲区到销毁浮层的间隔、松键后输入穿透和快速重新打开。以上测试使用私有 D-Bus，会短暂显示浮层。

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

## 独立工作区预览

`cosmic-switcher --overview` 在活动输出上打开独立预览，再次执行或按 Esc 退出。共用常驻切换器的窗口、图标、捕获和输出连接，无需修改 cosmic-workspaces。顶栏按顺序展示工作区与应用图标。点选或使用方向键切换工作区，图钉固定与取消固定。点击预览可激活窗口，关闭按钮请求应用正常关闭。按住预览拖放到最后的空工作区，即可让系统动态新增工作区。

普通方向的共享内存画面直接处理 12 逻辑像素的四角并标记局部损伤，随后使用原有 Wayland 子表面显示，不需要全帧纹理复制。旋转的画面和仅支持 DMA 的输出保留原始边角。最多 24 个窗口同时使用实时画面，额外窗口显示应用图标。Alt+Tab、Super+Tab 的采集策略保持原样。

`make update` 更新已有常驻切换器，继续使用原有快捷键。独立预览顶部展示应用图标而非整屏壁纸缩略图，暂未接入原版的键入搜索与工作区重排。因此保留已有的 `cosmic-workspaces` 入口与手势映射，不自动覆盖。隔离测试见 [嵌套测试](../cosmic-shell-kit/tests/nested.sh)。
