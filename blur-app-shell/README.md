# Blur App Shell

为 Pop!_OS 26.04 上的 COSMIC 窗口单独设置背景模糊。项目包含 GTK 4 中文设置程序和一个针对 `cosmic-comp` 的编译期补丁，使用合成器自带的背景模糊着色器。适配版本为 `0.1~1798052684~26.04~2b5c481`，架构为 amd64。

## 使用

在项目目录运行以下命令可以先看设置页。未载入补丁时只能保存规则。

```sh
./blur_app_shell.py
```

如果已有 `build/cosmic-comp`，可直接运行安装命令。安装后保存工作，注销并重新登录 COSMIC，在启动器中搜索“应用背景模糊”。

```sh
./install.py
```

安装只作用于当前用户。安装器将合成器放在 `~/.local/lib/blur-app-shell/`，在 `~/.local/bin/cosmic-comp` 的系统启动命令前插入版本检查和启动分支，保留已有手势与光标设置。它还写入 `~/.local/bin/blur-app-shell` 和用户级桌面入口。系统的 `/usr/bin/cosmic-comp` 保持原样。登录环境须优先从 `~/.local/bin` 查找命令。系统包版本变化后会回退到系统合成器。

### COSMIC 浮层

左侧顶部固定列出 Search Light 和 Switcher，支持按名称、快捷键或中文关键词搜索。两项各自保存开关、预设、磨砂厚度和玻璃不透明度。Switcher 的两种切换模式共用一项设置。

| 浮层 | 快捷键 | 初始不透明度 | 配置键 |
| --- | --- | --- | --- |
| Search Light | Super+Space | 82% | `layer:cosmic-search-light` |
| Switcher | Super+Tab、Alt+Tab | 88% | `layer:cosmic-switcher` |

两项设置只影响底板，文字、图标和实时预览保持清晰。关闭开关后使用不透明底板。两个客户端每次打开浮层时读取 `rules.json`，合成器通过 `panel-blur.patch` 对指定的 layer-shell 名称应用强度。尚未保存规则时强度沿用系统主题，本机 High 对应第 9 档。

更新客户端后，下次打开浮层即可看到不透明度和开关变化。没有启用独立规则时，构建默认省略浮层补丁，使用系统磨砂。首次保存独立强度后，执行 `dam run comp` 并在构建完成后重新登录一次，之后调整强度无需再注销。独立构建可用 `PANEL_BLUR=1` 显式加入补丁。保留窗口记忆时使用 `../cosmic-window-state/build.sh` 构建组合版本。运行 `tests/panels.sh` 可在独立桌面验证两项设置，使用系统磨砂时改为 `SYSTEM_LAYER_STRENGTH=1 tests/panels.sh`，需先构建两个客户端及合成器。

### 普通应用

- 默认列出当前桌面应用菜单可见的 GUI 启动项，包括已导出桌面入口的 Flatpak。隐藏项、纯终端项和没有桌面入口的程序不列出。运行 `./blur_app_shell.py --list` 查看 ID 与名称。
- 左侧开关独立生效。关闭开关会恢复应用和系统原有行为，因此系统原生模糊可能仍然可见。
- 预设“磨砂效果”为 10 档、82%，「玻璃效果」为 4 档、68%。手动调整会记住自定义值。厚度范围为 1–14，不透明度为 20%–100%。示意图不读取桌面内容。
- 合成器无法区分应用自行绘制的背景与文字。降低不透明度会影响整个客户区，背景窗口也可能透出来。对已有透明背景的终端等程序，建议从 100% 开始。完全不透明的应用在 100% 时会遮住模糊层。
- 使用桌面文件 ID 和 StartupWMClass 匹配 Wayland app_id 或 XWayland WM_CLASS 的 class 字段，忽略大小写。匹配失败时可在“额外匹配的窗口 ID”中输入实际 ID，用逗号隔开。多个程序共用同一 ID 时无法单独区分。
- 规则自动保存到 `$XDG_CONFIG_HOME/blur-app-shell/rules.json`，默认在 `~/.config` 下。补丁每 300 毫秒检查文件元数据，变化时重读并触发重绘。无需常驻设置窗口。高强度和大面积模糊会增加 GPU 开销。

## 回退

如果登录异常，可从 TTY 创建停用标记，下次启动会跳过补丁。

```sh
mkdir -p ~/.config
touch ~/.config/disable-blur-app-shell
```

删除该标记可恢复启用。卸载时在本项目目录运行 `./install.py --remove`，然后重新登录。卸载保留规则。

## 从源码构建

需要 Rust stable ≥ 1.95、Cargo、C/C++ 构建工具、pkg-config、patch、启用了 Pop!_OS 源码索引的 APT 和数 GB 可用空间。设置页依赖 python3-gi、gir1.2-gtk-4.0、python3-pil。编译依赖见本机 `apt-cache showsrc cosmic-comp` 中的 Build-Depends。脚本在缺少常用开发包时尝试将它们下载解包至 build/deps，不使用 sudo。

```sh
./build.sh
```

构建脚本校验源包 SHA-256，应用 `cosmic-comp.patch`，从随包提供的 vendor.tar 离线编译 Rust 依赖。可通过 `JOBS=2 ./build.sh` 限制并行度。更换补丁后请使用干净构建目录。接入 [DAM 自动维护](../cosmic-auto-build/) 后，系统升级会触发重建，失败时下次登录使用系统版。独立安装仍需手动移植。

## 验证

`./tests/render.sh` 使用独立 HOME、Xvfb、D-Bus 和软件渲染的嵌套 COSMIC。需要 xvfb、xauth、dbus-run-session、ImageMagick、desktop-file-utils、python3-gi-cairo。它测试设置保存、安装卸载，然后在条纹背景前创建白色窗口，对比关闭、低强度、高强度、再次关闭时的像素，并检查窗口外的条纹保持不变。测试不会切换当前桌面会话。

补丁中的 Rust 匹配测试可在解包后的 cosmic-comp 目录、配置好开发库路径后运行 `cargo +stable test --frozen --lib app_blur::tests`。

许可证为 GPL-3.0-only。补丁基于 System76 及贡献者的 cosmic-comp。

## COSMIC 标题栏字体

构建脚本同时应用 `title-font.patch`。合成器绘制的普通窗口标题和堆叠标签使用窗口当前 COSMIC 主题中的界面字体，保留普通标题粗体、活动标签半粗体和原有字号。应用自绘的标题栏由应用控制。首次安装或替换二进制后需要重新登录。之后切换主题字体会触发重绘。

运行 `bash tests/title-font.sh` 可在 Xvfb 中启动独立的合成器和 XWayland 测试窗口，验证切换字体再还原后的渲染结果。需要 Xvfb、Xwayland、xmessage、ImageMagick、Pillow、OPPO Sans 和 DejaVu Serif。

## 应用自绘边框和阴影

合成器分别判断标题栏、外框和阴影。标题栏决定由谁提供移动、关闭等窗口操作。外框决定是否附加圆角、描边和焦点框。弹窗不额外添加描边。新应用无需登记 ID。窗口角色根据协议属性判断，外框位置优先按应用声明的几何范围计算，不增加后台服务。

### 标题栏

- Wayland 沿用 COSMIC 的 xdg-decoration 或 KDE 装饰协商结果。没有参与协商的应用保留自己的标题栏。协商为服务端装饰时由系统提供标题栏，应用也可以把选择交给桌面。
- XWayland 读取 `_MOTIF_WM_HINTS`。应用只请求边框、要求不加装饰或通过 `ALL | TITLE` 排除标题栏时都不加。缺少 Motif 提示但提供非零 `_GTK_FRAME_EXTENTS` 时视为客户端装饰。普通旧式窗口和对话框缺少两种提示时保留系统操作按钮。菜单、提示、通知和拖放图标等无需标题栏。
- 不通过标题文字、应用名或阴影宽度猜测主窗口是否自绘标题栏。独立欢迎页的角色标记另行处理。

### 圆角、描边和阴影

1. **圆角优先沿用应用的形状。** 需要补圆角时调用 COSMIC 原生裁剪。普通主窗跟随系统窗口半径，独立弹窗、菜单和对话框跟随主题小圆角。当前分别为 16 和 12 个逻辑像素。只有主窗额外绘制描边和焦点框。
2. **外部阴影只保留一层。** 应用自绘圆角和阴影一起保留。如果没有阴影，或裁剪直角时连同外侧阴影一起裁掉，COSMIC 使用同一内容边界绘制系统阴影。辅助窗使用原生强度的 75%。背景模糊和阴影的内缘使用同一组圆角，避免圆弧外露出方块。

`client-frames.patch` 中的 `frame_role()` 只区分窗口用途。`shape()` 统一选择内容边界、半径、裁剪和阴影。应用窗口、桌面图层的 Wayland 菜单和明确标记的 X11 菜单共用 `push_popup()`。不为新应用增加主题或补丁，不改布局尺寸、点击范围或系统标题栏协商。

独立启动欢迎页、最大化及全屏主窗不补圆角或阴影。独立弹窗按自身状态处理。平铺继续遵循系统开关，本机关闭平铺阴影。COSMIC 堆叠标签组按整组绘制。输入法专用弹窗、面板本体、X11 工具提示和拖放图标保留原有处理。

**怎样识别窗口**

- Wayland 参考父窗口、模态标记、最小和最大尺寸。GTK 4 会给部分主窗创建 xdg_dialog，只有无最小尺寸约束的非模态 xdg_dialog 按辅助窗处理。xdg_popup 与输入法专用协议分开处理。微信转发选择器沿用 `wechat-dialog.patch` 的判断。
- XWayland 参考窗口类型、临时关系、模态、跳过任务栏和固定尺寸等属性。绕过窗口管理的表面仅处理明确标记的菜单、下拉框、组合框和对话框。WPS 保留文档标题及辅助窗识别，导出、错误报告和启动页不加框。
- 欢迎页优先使用 X11 的 SPLASH 类型，并识别明确的应用标识或标题。没有单独窗口的应用内浮层、欢迎页和绘制在内容内部的边线都交给应用。

**怎样识别自绘圆角**

合成器优先使用 COSMIC 的圆角协议。全不透明的矩形无需读取像素。对没有上报半径的透明表面，在已有的横纵采样之外检查主体上下边缘是否缩短。已缩短就保留自绘外形。按实际缓冲缩放区分半透明细边和外部阴影，避免把 2 倍缩放的一条细边误认为两层像素的阴影。缓存只存结果，尺寸、缩放或外侧区域重绘时复查，连续重绘时限制采样频率。

合成器无法单独处理应用内部绘制的弹层。错误的几何提示、不可读的纹理、非矩形内容或不明确的窗口类型也可能导致判断偏差。无法可靠测量时保留应用外形并跳过补绘阴影。普通 Wayland 工具提示和菜单都可能使用 xdg_popup。

**回归测试**

运行 `bash tests/client-frames.sh` 检查 Wayland 与 XWayland 的主窗、直角菜单、自绘小圆角、阴影缺口、透明留白、部分边距、原生阴影、动态增加与移除阴影、双倍缩放的半透明细边、最大化、全屏及欢迎页。运行 `bash tests/wechat.sh` 检查微信模拟窗口。测试使用独立 Xvfb 桌面，需要 C 编译器、Wayland 和 X11 开发库、含 staging/xdg-dialog 的 wayland-protocols、XWayland、ImageMagick 及 Pillow。
