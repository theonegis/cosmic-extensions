# COSMIC Shell Kit

本项目让现有的 COSMIC 顶栏条目直接使用用户级客户端。面板按需启动组件，不增加常驻服务。

- 通知中心通过面板分配的专用连接接收通知，按应用折叠，支持展开、调用动作、单条或按组清除、全部清除和勿扰设置。最近 100 条记录只保存在内存中。应用名和正文显示为纯文本，不加载外部图片。每条至多显示两个附加按钮。启用自研横幅后，通知中心重新连接时可从服务同步历史。
- 应用库和工作区按钮继续调用当前用户的 `cosmic-app-library` 与 `cosmic-workspaces` 入口。
- 音频、蓝牙、电源菜单和平铺直接运行系统原版。仅为这四个进程优先加载专用的 Colloid-Tabler 图标目录。天气、输入法和 Status Hub 不变。
- 网络通过 NetworkManager 读取当前连接、信号、地址和速率。支持无线网络、已保存连接、VPN、飞行模式和网络设置入口。350 毫秒内的接入点变化合并刷新。认证请求限于选中的连接，关闭弹窗会清除输入，旧式 WEP 和 OWE 网络请在系统设置中配置。
- 电池通过 UPower 判断外接电源、充电和剩余时间。沿用原小程序的 `show_percentage` 设置。根据本机服务显示电源模式、充电上限、屏幕亮度和键盘背光。亮度在松开滑块时提交。没有独显进程列表。
- 两个模式使用同一 Release 二进制。面板按原有 ID 分别启动，维持间距、顺序和各自的弹窗。图标在编译时嵌入，不依赖下载的源码包。

## 顶栏弹窗布局

网络、电池、通知中心、天气、隐私、运行中的应用和状态中心沿用系统主题。主内容四周留 16 个逻辑像素，分组间隔 14。设置行左侧显示名称，右侧放开关，文字与开关之间至少留 12。无线网络列表整行可点，锁图标靠右。电源模式和隐私页签等宽，选项间隔 8。

弹窗、[桌面小组件](../cosmic-desktop-widgets/)和通知横幅共用 [glass.rs](src/glass.rs)。磨砂由合成器提供，单层底色跟随系统明暗、强调色和磨砂强度。背景有轻微的透明度渐变，正文、控件与图标独立绘制。底色根据明暗主题在最不利的黑色或白色背景上估算正文对比度，低于 4.5∶1 时加深底板。高对比度主题使用实色。顶栏弹窗跟随 COSMIC 的小程序磨砂开关，横幅跟随系统界面磨砂开关，关闭相应开关后使用不透明背景。系统原版音频、蓝牙等组件仍按系统主题绘制。

以上顶栏组件共用 [popup.rs](src/popup.rs)。列表滚动时显示 4 个逻辑像素宽的滚动条，停下约 800 毫秒后隐藏。空闲时没有定时轮询。构建单个组件时保留仓库目录结构，Tabler 天气构建和隐私组件的 DAM 安装会自动带上这两个文件。

## 部署到已配置的桌面

前提是已经安装 DAM、[Tabler 顶栏](../cosmic-tabler-icons)、Colloid-Tabler 用户主题及 [GTK 4 浮层](../cosmic-overlays) 构建依赖。在本目录运行以下命令。

```sh
cargo build --release --locked
python3 -B install.py --enable-panel
```

已有部署仅升级顶栏时可用 `python3 -B install.py --panel-only`。安装器核对已知的启动脚本和 DAM 客户端维护文件，遇到本地改动则保留并停止。已安装程序的缺库修复由 DAM 负责。不传 `--enable-panel` 时仅安装文件，不改变启用状态。顶栏在下一次启动时加载，不重启当前面板，不修改面板条目、桌面显示设置或快捷键。要暂时使用原组件，创建 `~/.config/disable-cosmic-shell-kit` 后重新登录。移除此文件可重新启用。

## 接管工作区预览与桌面图标

在已有 DAM、常驻 Switcher 和上述 Shell Kit 的机器上，运行以下命令。升级时先同步 [DAM 后端](../cosmic-dam/backend)，并按需更新[视觉测试工具](../cosmic-auto-build/)。

```sh
make -C ../cosmic-switcher release
(cd ../cosmic-overlays && ./build-local build --release --locked)
bash tests/nested.sh
make -C ../cosmic-switcher update
python3 -B install.py
python3 -B enable.py
```

`enable.py` 核对 Release 二进制、用户服务和已有入口。遇到其他人改过的启动器会保留原文件并停止。重新登录后，原来的 `cosmic-workspaces` 和 `cosmic-files-applet` 用户入口分别连接常驻切换器和独立图标层。系统程序、顶栏、手势、快捷键及桌面显示选项保持不变。DAM「常驻功能」分别控制这两项，`dam run clients` 检查运行库。

- [工作区预览](../cosmic-switcher/#独立工作区预览) 可用四指上滑、顶栏按钮或 `cosmic-switcher --overview` 打开。点击切换，拖动缩略图排序，把窗口拖进最后一张空白缩略图创建新工作区。输入搜索跟随系统的「键入时」设置。
- [桌面图标](../cosmic-overlays/#独立桌面图标) 按显示器布局。即使全部图标关闭，仍能右键添加桌面组件。拖放复制，剪切后粘贴移动。批量框选、压缩解压和清空回收站请使用文件管理器。

## 独立通知横幅

先完成顶栏安装。已有旧版 DAM 通知任务时，先运行 `systemctl --user disable --now desktop-repair@notifications.{path,timer}`。再运行 `python3 -B install.py --enable-banners`。安装器仅接管空缺入口或已知的 DAM 版本。保留系统包和面板布局。需要 COSMIC 会话优先搜索 `~/.local/bin`，下次登录生效。

会话用一对专用套接字启动面板和通知服务。用户级 `cosmic-notifications` 入口运行 Shell Kit 的 `banners` 模式，接收桌面通知，读取原来的通知配置，显示跟随主题的 12 px 圆角横幅。每条横幅单独向合成器请求对应圆角和背景磨砂，横幅之间不覆盖底板。支持替换、关闭、默认操作、附加按钮、图标、进度、链接和应用指定的提示音。普通横幅超时后仍可从铃铛操作，临时通知不进入历史。勿扰抑制横幅。服务结束时清空内存记录。不要在已有服务时手动并行启动第二个实例。

横幅按实际字体和可用宽度排版，标题和正文均可换行。连续长链接也可折行。短消息更新为长消息或缩短时，横幅和堆叠间距一起调整。单条上限为 320 个逻辑像素，超出后可滚动查看文字，关闭、进度和操作按钮保留在外侧。为限制内存占用，横幅的标题和原始正文各最多保留 8192 个字符，超过时加省略号。通知中心仍使用独立的正文摘要。

`dam run clients` 检查依赖与入口，不重启面板。创建 `~/.config/disable-cosmic-banners` 后重新登录可使用原版服务，删除标记后重新登录恢复。只切换横幅不会改动顶栏插件列表。

## 验证

隔离测试使用临时 HOME、D-Bus 和嵌套桌面。设置 BANNER_BLUR 为 1 或 0 可分别检查启用和关闭时的 Wayland 磨砂请求。最后一项还会启动原版面板，测试从铃铛回传操作。

```sh
ONLY_BANNERS=1 BANNER_BLUR=1 bash tests/nested.sh
ONLY_BANNERS=1 BANNER_BLUR=0 OVERVIEW_LIGHT=1 bash tests/nested.sh
ONLY_BANNERS=1 BANNER_PANEL=1 OVERVIEW_LIGHT=1 bash tests/nested.sh
```

其他回归测试


```sh
cargo test --release --locked
XDG_CONFIG_HOME=$(mktemp -d /tmp/dam-shell-test-XXXXXXXX) dbus-run-session -- cargo test --release --locked panel_connection -- --ignored
bash tests/nested.sh
```

第二条使用私有 D-Bus 和模拟的面板连接验证通知传输。第三条需要上方安装步骤生成的 SVG、三个项目的 Release 构建、Xvfb、libXtst、Pillow、strace 和可启动嵌套会话的 cosmic-comp。测试在临时用户目录内检查图标显隐、文件重命名、工作区预览的清晰度和四角、拖放、四种系统组件实际加载的图标路径，以及两个按钮的启动。日志和测试截图保存在忽略的 build 目录中。该测试不向正在运行的桌面注入输入，也不替代真实登录后的面板联调。

代码采用 GPL-3.0-only。图标来源和授权见 [Tabler 许可](../cosmic-tabler-icons/assets/LICENSE)。


## 顶栏回归测试

在本目录运行 `cargo test --locked --release`。已登录 COSMIC 时可用 `cargo test --locked --release host_read -- --ignored` 核对系统接口，不切换网络或电源状态。构建 Release 后运行 `tests/controls.sh`，通过 Xvfb、独立会话总线和临时用户目录启动嵌套桌面，验证两个图标绘制及菜单开合。测试需要 XTest、Pillow、xwininfo 和本机网络服务。打开网络菜单可能触发无线扫描。
