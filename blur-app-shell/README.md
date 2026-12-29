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

更新客户端后，下次打开浮层即可看到不透明度和开关变化。独立磨砂强度需要安装新版合成器并重新登录一次，之后调整无需再注销。保留窗口记忆时使用 `../cosmic-window-state/build.sh` 构建组合版本。运行 `tests/panels.sh` 可在独立桌面验证两项设置，需先构建两个客户端及合成器。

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

合成器分开判断标题栏和外框。前者决定由谁提供移动、关闭等窗口操作，后者决定是否附加圆角、阴影、描边和焦点框。新应用无需登记 ID。判断使用当前窗口的协议属性，不采集屏幕像素，不增加后台服务。

### 标题栏

- Wayland 沿用 COSMIC 的 xdg-decoration 或 KDE 装饰协商结果。没有参与协商的应用保留自己的标题栏。协商为服务端装饰时由系统提供标题栏，应用也可以把选择交给桌面。
- XWayland 读取 `_MOTIF_WM_HINTS`。应用只请求边框、要求不加装饰或通过 `ALL | TITLE` 排除标题栏时都不加。缺少 Motif 提示但提供非零 `_GTK_FRAME_EXTENTS` 时视为客户端装饰。普通旧式窗口和对话框缺少两种提示时保留系统操作按钮。菜单、提示、通知和拖放图标等无需标题栏。
- 不通过标题文字、应用名或阴影宽度猜测主窗口是否自绘标题栏。独立欢迎页的角色标记另行处理。

### 外框和阴影

浮动与平铺的独立窗口都先检查角色和边界，通过后才按原有主题设置绘制。堆叠分组保留系统行为，最大化和全屏不额外加外框。缺少可靠边界时跳过额外修饰，不改变应用的输入区域和原生调整大小的范围。

- Wayland 排除有父窗口、模态或宽高都固定的窗口。无最小尺寸约束的非模态 xdg_dialog 也按辅助窗处理。GTK 4 可以给普通主窗口创建 xdg_dialog，因此需要综合判断。菜单等 xdg_popup 走独立路径。微信转发选择器保留 `wechat-dialog.patch` 的特殊识别。
- XWayland 排除临时子窗口、模态框、绕过窗口管理的窗口、跳过任务栏的窗口、固定尺寸窗口和非普通类型。
- Wayland 使用 `set_window_geometry`，XWayland 使用 Smithay 已扣除 `_GTK_FRAME_EXTENTS` 的几何范围，均为逻辑坐标。对四边中点检查输入区域和不透明区域是否覆盖，允许单边、不对称、多个矩形拼接和区域减法。不设最小阴影宽度，不用输入区域直接裁剪。边界越界、提示互相矛盾，或者透明缓冲区只有全尺寸且缺乏不透明区域与 COSMIC 圆角提示时，保留应用自己的边缘。

独立启动欢迎页由应用自行绘制。即使未提供 Motif 装饰提示，XWayland 的 `_NET_WM_WINDOW_TYPE_SPLASH` 也会跳过系统标题栏、裁剪、描边、焦点框、阴影及额外的应用模糊效果。Wayland 没有统一的闪屏类型，两种后端都补充识别明确的窗口标识或标题，例如 `org.example.App.SplashScreen`、`Splash Screen` 和 `应用名 - 欢迎页`。窗口复用时按当前属性重新判断。应用在普通主窗口内部绘制的欢迎内容无法单独识别，主窗口仍沿用桌面设置。

WPS 的 XWayland 窗口使用更严格的主窗体识别。先排除闪屏、对话框、临时窗口和固定大小弹窗，再按中英文标题判断 WPS Office 首页、文档主窗口和独立编辑窗口。输出为 PDF、独立异常报告窗口（transerr）和未标为对话框的辅助窗都不添加外框。其他语言或特殊标题的主窗口可能不匹配。测试需要 wayland-protocols 提供 staging/xdg-dialog/xdg-dialog-v1.xml。

协议无法完全区分伪装成普通主窗口的独立辅助窗，固定尺寸的主窗口也可能被当作辅助窗。四边检查依赖应用给出的区域，错误声明为不透明的阴影或内容内部自行画出的留白无法可靠识别。

运行 `tests/client-frames.sh` 可在隔离桌面验证 Wayland 和 XWayland 标题栏协商、四边像素贴合、透明边距与两倍缓冲缩放，另需 C 编译器、Wayland 和 X11 开发库、wayland-protocols、XWayland 及 Pillow。运行 `tests/wechat.sh` 验证微信弹窗、主窗口和其他应用的模拟窗口。
