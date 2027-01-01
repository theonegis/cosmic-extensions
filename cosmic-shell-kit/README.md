# COSMIC Shell Kit

本项目让现有的 COSMIC 顶栏条目直接使用用户级客户端。面板按需启动组件，不增加常驻服务。

- 通知中心通过面板分配的专用连接接收通知，按应用折叠，支持展开、调用动作、单条或按组清除、全部清除和勿扰设置。最近 100 条记录只保存在内存中。应用名和正文显示为纯文本，不加载外部图片。每条至多显示两个附加按钮。系统仍负责接收通知和弹出横幅，现有横幅字体适配仍然有效。
- 应用库和工作区按钮继续调用当前用户的 `cosmic-app-library` 与 `cosmic-workspaces` 入口。
- 音频、蓝牙、电源菜单和平铺直接运行系统原版。仅为这四个进程优先加载专用的 Colloid-Tabler 图标目录。电池充电状态和网络扫描逻辑仍依赖现有组件，因此保留它们的构建和维护。天气、输入法和 Status Hub 不变。

## 部署到已配置的桌面

前提是已经安装 DAM、[Tabler 顶栏](../cosmic-tabler-icons)、Colloid-Tabler 用户主题及 [GTK 4 浮层](../cosmic-overlays) 构建依赖。在本目录运行以下命令。

```sh
cargo build --release --locked
python3 -B install.py --enable-panel
```

安装器核对已知的启动脚本和 DAM 客户端维护文件，遇到本地改动则保留并停止。已安装程序的缺库修复由 DAM 负责。不传 `--enable-panel` 时仅安装文件，不改变启用状态。顶栏在下一次启动时加载，不重启当前面板，不修改面板条目、桌面显示设置或快捷键。要暂时使用原组件，创建 `~/.config/disable-cosmic-shell-kit` 后重新登录。移除此文件可重新启用。

## 独立试用

- [独立工作区预览](../cosmic-switcher) 运行 `cosmic-switcher --overview`。支持 12 像素圆角预览和拖放，尚无整屏工作区缩略图、键入搜索和工作区排序。原有手势和按钮继续使用既有入口。
- [桌面图标](../cosmic-overlays) 运行 `~/.local/lib/cosmic-shell-kit/cosmic-overlays desktop`。读取现有桌面显示设置。若原本关闭图标，运行后仍不显示。仅在没有其他桌面图标程序运行时试用。尚未接管多显示器布局和原有右键菜单，不添加自启动。

## 验证

```sh
cargo test --release --locked
XDG_CONFIG_HOME=$(mktemp -d /tmp/dam-shell-test-XXXXXXXX) dbus-run-session -- cargo test --release --locked -- --ignored
bash tests/nested.sh
```

第二条使用私有 D-Bus 和模拟的面板连接验证通知传输。第三条需要上方安装步骤生成的 SVG、三个项目的 Release 构建、Xvfb、libXtst、Pillow、strace 和可启动嵌套会话的 cosmic-comp。测试在临时用户目录内检查图标显隐、文件重命名、工作区预览的清晰度和四角、拖放、四种系统组件实际加载的图标路径，以及两个按钮的启动。日志和测试截图保存在忽略的 build 目录中。该测试不向正在运行的桌面注入输入，也不替代真实登录后的面板联调。

代码采用 GPL-3.0-only。图标来源和授权见 [Tabler 许可](../cosmic-tabler-icons/assets/LICENSE)。
