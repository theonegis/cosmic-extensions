# COSMIC Shell Kit

本项目让现有的 COSMIC 顶栏条目直接使用用户级客户端。面板按需启动组件，不增加常驻服务。

- 通知中心通过面板分配的专用连接接收通知，按应用折叠，支持展开、调用动作、单条或按组清除、全部清除和勿扰设置。最近 100 条记录只保存在内存中。应用名和正文显示为纯文本，不加载外部图片。每条至多显示两个附加按钮。系统仍负责接收通知和弹出横幅，现有横幅字体适配仍然有效。
- 应用库和工作区按钮继续调用当前用户的 `cosmic-app-library` 与 `cosmic-workspaces` 入口。
- 音频、蓝牙、电源菜单和平铺直接运行系统原版。仅为这四个进程优先加载专用的 Colloid-Tabler 图标目录。天气、输入法和 Status Hub 不变。
- 网络通过 NetworkManager 读取当前连接、信号、地址和速率。支持无线网络、已保存连接、VPN、飞行模式和网络设置入口。350 毫秒内的接入点变化合并刷新。认证请求限于选中的连接，关闭弹窗会清除输入，旧式 WEP 和 OWE 网络请在系统设置中配置。
- 电池通过 UPower 判断外接电源、充电和剩余时间。沿用原小程序的 `show_percentage` 设置。根据本机服务显示电源模式、充电上限、屏幕亮度和键盘背光。亮度在松开滑块时提交。没有独显进程列表。
- 两个模式使用同一 Release 二进制。面板按原有 ID 分别启动，维持间距、顺序和各自的弹窗。图标在编译时嵌入，不依赖下载的源码包。

## 部署到已配置的桌面

前提是已经安装 DAM、[Tabler 顶栏](../cosmic-tabler-icons)、Colloid-Tabler 用户主题及 [GTK 4 浮层](../cosmic-overlays) 构建依赖。在本目录运行以下命令。

```sh
cargo build --release --locked
python3 -B install.py --enable-panel
```

已有部署仅升级顶栏时可用 `python3 -B install.py --panel-only`。安装器核对已知的启动脚本和 DAM 客户端维护文件，遇到本地改动则保留并停止。已安装程序的缺库修复由 DAM 负责。不传 `--enable-panel` 时仅安装文件，不改变启用状态。顶栏在下一次启动时加载，不重启当前面板，不修改面板条目、桌面显示设置或快捷键。要暂时使用原组件，创建 `~/.config/disable-cosmic-shell-kit` 后重新登录。移除此文件可重新启用。

## 接管工作区预览与桌面图标

在已有 DAM、常驻 Switcher 和上述 Shell Kit 的机器上，运行以下命令。升级时先同步 [DAM 后端](../cosmic-dam/backend) 和 [自动维护配方](../cosmic-auto-build/)，避免旧任务恢复已退役的补丁。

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

## 验证

```sh
cargo test --release --locked
XDG_CONFIG_HOME=$(mktemp -d /tmp/dam-shell-test-XXXXXXXX) dbus-run-session -- cargo test --release --locked panel_connection -- --ignored
bash tests/nested.sh
```

第二条使用私有 D-Bus 和模拟的面板连接验证通知传输。第三条需要上方安装步骤生成的 SVG、三个项目的 Release 构建、Xvfb、libXtst、Pillow、strace 和可启动嵌套会话的 cosmic-comp。测试在临时用户目录内检查图标显隐、文件重命名、工作区预览的清晰度和四角、拖放、四种系统组件实际加载的图标路径，以及两个按钮的启动。日志和测试截图保存在忽略的 build 目录中。该测试不向正在运行的桌面注入输入，也不替代真实登录后的面板联调。

代码采用 GPL-3.0-only。图标来源和授权见 [Tabler 许可](../cosmic-tabler-icons/assets/LICENSE)。


## 顶栏回归测试

在本目录运行 `cargo test --locked --release`。已登录 COSMIC 时可用 `cargo test --locked --release host_read -- --ignored` 核对系统接口，不切换网络或电源状态。构建 Release 后运行 `tests/controls.sh`，通过 Xvfb、独立会话总线和临时用户目录启动嵌套桌面，验证两个图标绘制及菜单开合。测试需要 XTest、Pillow、xwininfo 和本机网络服务。打开网络菜单可能触发无线扫描。
