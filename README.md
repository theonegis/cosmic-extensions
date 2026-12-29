# 个人自用的 COSMIC 桌面扩展

这些扩展用于 Pop!_OS 26.04 上的 COSMIC 桌面。点击项目名称可查看依赖、安装步骤和回退方法。

## 项目一览

| 项目 | 功能 |
| --- | --- |
| [Blur App Shell](blur-app-shell/) | 在「应用背景模糊」中分别调整 Search Light、Switcher 和普通应用的磨砂强度与不透明度。合成器补丁还支持主题标题栏字体和自绘边框识别。 |
| [COSMIC Auto Build](cosmic-auto-build/) | 在系统升级后自动重建并校验合成器、文件管理器和桌面图标进程，保留系统原版作为回退入口。 |
| [COSMIC Search Light](cosmic-search-light/) | 按 `Super + Space` 搜索应用、设置和文件，计算或运行命令。单按 Super 保留系统搜索。 |
| [COSMIC Icon Fix](cosmic-icon-fix/) | 修复工作区预览、应用切换与窗口切换中误显示通用齿轮的问题，兼容 Unite App Icons。 |
| [COSMIC Switcher](cosmic-switcher/) | 用 `Super + Tab` 按应用切换，或用 `Alt + Tab` 跨显示器和工作区查看窗口标题与实时缩略图。 |
| [COSMIC Window State](cosmic-window-state/) | 按应用记住浮动窗口的位置、大小和最大化状态，支持 Wayland 和 XWayland。 |
| [COSMIC Tabler Icons](cosmic-tabler-icons/) | 仅在顶栏使用 Tabler 线性图标，保留动态信号、电量、天气和通知状态，独立于 Dock 与系统主题。 |
| [COSMIC Weather](cosmic-weather/) | 在顶栏显示天气，支持多城市收藏、中文和拼音搜索、未来 5 小时及最多 5 天的预报。 |
| [COSMIC Desktop Widgets](cosmic-desktop-widgets/) | 在桌面独立拖动磨砂玻璃天气、月历和异形 CPU 与内存监控组件。 |
| [COSMIC Panel IME](cosmic-panel-ime/) | 为面板小程序转发 Wayland `text-input-v3` 协议，让支持该协议的小程序使用系统输入法候选窗。 |
| [Quicklook](quicklook/) | 在 COSMIC Files 或桌面双击文件时使用系统默认应用。桌面选中图标后按空格或 F2 重命名，按 Enter 打开。在文件管理器中按空格键用 Peek 预览，按 `Ctrl + 空格` 打开详情侧栏。 |
| [Unite App Icons](unite-app-icons/) | 配合 Colloid 图标主题和 Desktop Appearance Manager 统一应用图标的视觉尺寸，保留原始图标和启动命令。 |

## 近期更新

### 搜索与切换浮层的磨砂效果

打开「应用背景模糊 → COSMIC 浮层」，可以分别设置 Search Light 和 Switcher 的磨砂开关、强度和底板不透明度。Search Light 默认不透明度为 82%，Switcher 为 88%。应用切换和窗口切换共用 Switcher 设置，文字、图标和窗口预览保持清晰。

独立调节强度需要带有 [浮层磨砂补丁](blur-app-shell/panel-blur.patch) 的合成器。首次安装后重新登录，之后调整设置，重新打开浮层即可生效。

### 文件打开与预览

双击文件、按回车或选择“打开”时，文件管理器和桌面图标都会按文件类型向 GIO 查询当前默认应用。这样可以避免把 Word 文档、表格等误交给按名称排在前面的其他程序。没有可用的处理程序或启动失败时，会弹出“打开方式”供你选择。

压缩包也遵循默认应用设置，仍可通过右键菜单解压。补丁保留现有文件关联，文件夹、桌面启动项和可执行文件的行为不变。详见 [Quicklook 安装和验证说明](quicklook/README.md)。

### 窗口切换和实时预览

- [COSMIC Icon Fix](cosmic-icon-fix/) 与切换器共用图标解析逻辑。每次打开预览或切换列表时读取当前主题和用户启动项，按应用 ID、StartupWMClass 和图标名匹配微信等应用。
- 修复连续捕获窗口缩略图时的预览问题。只捕获当前可见的条目，捕获失败时显示应用图标，关闭切换器后释放预览。
- 在支持 `ALT_HOLD` 的 Desktop Appearance Manager（DAM）和 input-remapper 配置下，按住左 Alt 时，焦点变化不会再让预览提前关闭。松开左 Alt 确认窗口选择，松开 Super 确认应用选择，两者互不干扰。
- 在任一模式下，加按 Shift 可反向切换，按 Esc 可取消。切换器不占用 `Ctrl + Tab`。

### 窗口外观和状态恢复

- **减少重复描边和阴影。** 对普通浮动窗口，COSMIC 根据 Wayland 窗口几何、输入区域或 XWayland 的 `_GTK_FRAME_EXTENTS` 判断应用是否自绘外框。识别成功后保留应用自己的圆角和阴影，跳过系统边线、焦点外框及额外阴影。应用未准确上报边距时仍可能误判。
- **微信弹窗。** 针对「发送给」等弹窗保留兼容规则，避免在透明留白外再画一圈边框。微信主窗口仍保留系统焦点提示。
- **记住上次关闭时的布局。** 同一应用的多个窗口共用最后关闭的普通浮动窗口记录。重新打开最大化窗口后，取消最大化可还原之前的尺寸。切换显示器后，窗口会限制在当前屏幕的可用区域内。对话框、全屏演示和自动平铺窗口不参与恢复。

### 顶栏天气和中文输入

安装 COSMIC Panel IME 后，在天气小程序的「管理城市」搜索框切换到中文输入法，即可使用 Fcitx5 的原生候选窗和 WowType 主题。中国大陆城市优先使用 UApi，失败时回退到 Open-Meteo。其他地区默认使用 Open-Meteo。

## 安装与升级

已安装 Blur App Shell、COSMIC Window State 和 Quicklook，并使用 Desktop Appearance Manager（DAM）时，可以按 [COSMIC Auto Build 安装说明](cosmic-auto-build/) 启用自动维护。系统包变更、登录和每六小时的定时检查都会触发校验。更新仓库中的补丁后，需重新运行 `python3 -B cosmic-auto-build/install.py` 同步到用户目录。

构建期间或校验失败时，新启动的程序使用系统原版。自动维护不会关闭当前会话。重建完成后，重新打开文件管理器窗口即可加载更新，重新登录可让合成器和桌面图标进程一并更新。

- **窗口记忆与磨砂效果共用合成器。** COSMIC Window State 复用 Blur App Shell 的构建目录和启动器。先按 [Blur App Shell 的说明](blur-app-shell/) 安装启动器，再按 [窗口记忆的说明](cosmic-window-state/) 构建并安装组合补丁。替换合成器后需要注销并重新登录。
- **天气小程序需要手动添加到顶栏。** 安装后打开「COSMIC 设置 → 桌面 → 面板 → 配置面板小程序」，添加「天气」。原生中文候选窗还需要面板提供文字输入协议。
- **升级系统前请核对版本。** 合成器、面板、文件管理器和工作区补丁分别针对特定版本的 `cosmic-comp`、`cosmic-panel`、`cosmic-files` 和 `cosmic-workspaces`。版本不匹配时，用户级启动器会回退到系统程序。各项目的适配版本和回退步骤见对应目录。
