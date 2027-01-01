# DAM · Desktop Appearance Manager

![DAM](local.cosmic.Appearance.svg)

在 COSMIC 的应用网格搜索「DAM」，或执行 `~/.local/bin/dam gui`。左上角与应用网格共用同一枚 SVG。窗口按页读取当前配置，搜索框仅筛选本页。点击右侧的更多按钮可查看其余操作和日志。关闭窗口不会停止已启用的服务，GUI 本身不常驻。

选中项、操作按钮与状态标签会跟随 COSMIC 当前的明暗模式、强调色、成功色及警告色。窗口打开时自动响应配色变化，不改写系统主题。构建时与浮层共用 [主题读取模块](../cosmic-overlays/src/theme.rs)。

## 安装

升级自动维护需先执行完整的 `(cd backend && ./install.sh)`。仅使用 `--hub-only` 不安装后台任务。WPS 和 Colloid-Tabler 的通用维护脚本取自同级的 `linux-config-tweak`，也可以设置 `LINUX_CONFIG_TWEAK`。详见[应用和组件维护](backend/#应用和组件维护)。

使用普通桌面账户。依赖 Rust 2024 工具链、GTK 4.12 或更新版及开发文件、pkg-config、Python 3、desktop-file-utils 和 gtk-update-icon-cache。先安装 [DAM 配置与命令行](backend/)。从本目录执行以下命令。WPS 输入法联动可选，详见后端说明。

```sh
# 已安装 DAM 的用户仅更新接口。首次部署时去掉 --hub-only。
(cd backend && ./install.sh --hub-only)
./build.sh
python3 -B install.py
~/.local/bin/dam gui
```

安装程序核验 Release 二进制与后端接口，沿用 `local.cosmic.Appearance.desktop`。合并应用背景模糊、隐私活动和桌面小组件的旧菜单项时，会核对文件名、启动命令和目标程序。保留顶栏小程序、用户自定义命令和独立程序。未部署 DAM 时，各组件仍可独立安装。

## 从哪里开始

| 页面 | 可以做什么 |
| --- | --- |
| 按需工具 | 预检或统一图标尺寸，扫描新应用，查看扩展状态、性能、外观和操作记录，按需生成恢复点。 |
| 常驻功能 | 管理登录服务、[输入法状态记忆](backend/#输入法状态记忆)和隐私权限，设置 Search Light 常用应用数。打开[应用与面板磨砂](../blur-app-shell/)，在同一行的「更多操作」同步启动项或启停应用磨砂。面板弹窗磨砂保留独立开关。 |
| 自动维护 | 管理配置变化和更新触发的维护工作，检查单项任务和日志。 |
| 桌面组件 | 添加或移除天气、月历、系统监控、设备状态和灵动岛，保留卡片位置。 |
| 顶栏组件 | 按左、中、右加载已安装的小程序。卸载仅从顶栏移除，保留程序和配置。 |
| 应用适配 | 管理单个应用的专项修复或启动方式。查看详情和修改后只读取该应用，点击刷新可重新加载全部应用。WPS 的选项主题、系统光标由各组件共用，完全退出 WPS 后重新启动生效。 |
| 快捷键 | 按组设置原生窗口排列和跨屏移动。在「工作区」设置数字键切换和全屏独占，逐键选择启动的应用，查看 Fcitx 5 切换键状态。 |

**窗口装饰** 可为 ChatGPT、微信、RSCode、腾讯会议和 FlClash 的原生 Wayland 主窗口叠加按钮。安装新版 [Wayland 扩展](../blur-app-shell/#主窗口装饰) 后，在「应用适配 → 应用名称 → ⋮」选择「窗口装饰 · 主窗口三键」。三个黑色符号下方常驻浅灰圆底。应用自己的矩形悬停高亮仍可能露出。若希望平时无圆底并保持磨砂连续，请使用「恢复原样」。保留按钮之间的标题栏背景、微信和 FlClash 的置顶键及其他功能键。首次启用或更新扩展后请完全退出相应应用，再从应用列表启动。已接入的主窗口下次提交画面时应用更改，必要时可最大化再还原。选择「窗口装饰 · 恢复原样」可单独关闭，不改变磨砂设置。命令行示例为 `dam hub controls chatgpt 3` 和 `dam hub controls chatgpt off`。

悬浮图标按 COSMIC 明暗配色绘制，点击仍落在应用原本的按钮上。登录状态或应用内部缩放改变时，按钮数量和位置可能变化。请使用默认界面缩放，登录后将两键切回三键。如果应用升级后位置不符，请恢复原样。系统显示缩放不需要调整。

「快捷键 → 应用启动」中，Super+E 唤起 Bennu，Super+Enter 打开 Warp，Super+B 打开 Google Chrome，Super+I 打开系统设置，Super+Space 打开自定义应用网格，Alt+Space 打开 Search Light。Ctrl+Space 留给 Fcitx 5，保留 Caps 短按切换输入法。

在「快捷键」点击「应用方案」一次应用 22 个原生绑定。光标与焦点跨屏用 Super+Ctrl+方向键，仅移动窗口用 Super+Alt+方向键，两者一起移动用 Ctrl+Alt+方向键。Super+0 到 Super+9 切换第 1 到第 10 个已有工作区。没有相邻屏幕或目标工作区时保持原位。操作不会创建固定工作区或更改手势。已有 DAM 用户需同步安装新版配置接口。

任务和配置由 `dam` 处理。窗口不自行修改系统文件，不会在打开页面时编译扩展。系统级操作可能请求授权。桌面组件及专项修复需要先安装对应扩展。终端界面可用 `dam tui` 打开。

启用新版 [DAM Greeter](../dam-greeter/) 后，「自动维护 → COSMIC 主题」会以默认桌面用户身份同步登录配色，无需常驻进程。登录器与锁屏各自独立。

## 检查

构建后运行 `python3 -B -m unittest` 验证入口清理。运行 `./test.sh` 在临时用户目录、Xvfb 和独立会话总线上切换七个页面，并验证常用应用数和快捷键更改。需要两个并排的仓库、Xvfb、xauth、xwininfo、libXtst 和 dbus-run-session。设置 `DAM_TEST_SCALE=2` 可测试双倍缩放。可用 `DAM_TEST_IMAGES` 指向已有目录保存测试截图，需要 ImageMagick。
