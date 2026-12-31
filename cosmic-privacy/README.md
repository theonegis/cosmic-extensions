# COSMIC Privacy

Rust 和 libcosmic 编写的顶栏隐私指示器，位于顶栏中央的天气组件之后。空闲时隐藏图标。麦克风、摄像头、画面捕获和键鼠控制使用不同的线框图标。截图和短暂的模拟输入保留约 5 秒提示，连续事件会续期。

## 查看和管理

单击图标打开面板。空闲时可在应用网格搜索「隐私活动」，或运行 `~/.local/bin/cosmic-privacy --manage`。

- **当前活动**按资源列出应用、来源、持续时间和可用的进程号。对支持的 PipeWire 流，点击「停止」前会再次核对节点身份。应用可以重新申请采集。
- **最近使用**最多显示 20 条已结束的活动，可手动清空。服务重启或注销后清除。
- **权限管理**仅列出 Portal 已保存、含明确应用 ID 的相机、麦克风和截图授权。允许、拒绝、重置都需要确认。重置后的询问行为由系统决定。修改授权未必终止现有会话，也无法约束绕过 Portal 直接访问设备的应用。

服务只记录事件元数据，不保存音视频、屏幕图像、按键内容或鼠标坐标。会话快照位于用户私有目录 `$XDG_RUNTIME_DIR/cosmic-privacy/status.json`。运行 `~/.local/bin/cosmic-privacy --status` 可查看本地状态，输出可能含应用名和进程号。

## 能检测到什么

| 来源 | 识别范围与限制 |
| --- | --- |
| PipeWire | 运行中的采集流，按连接区分麦克风、系统声音、摄像头和屏幕。虚拟设备、转发流可能标识不全。 |
| V4L2 | 当前用户可见的摄像头设备打开状态。仅打开设备不代表在录制。 |
| 桌面 Portal | 关联成功的截图、屏幕共享、远程控制请求和会话结束事件。依赖用户总线允许监测。已开启的远程会话不代表一直有输入。 |
| 定制 COSMIC 合成器 | 补充 Wayland 画面复制、窗口截图、虚拟键盘和 libei 模拟输入。过滤已知工作区和切换器预览。捕获画面无法证明已保存截图。libei 名称由客户端提供。 |

浏览器通常只能定位到浏览器进程。X11、无障碍接口、直接设备输入、服务启动前的会话等可能漏报。没有图标只代表当前未检测到活动。此工具用于提示和管理部分授权，无法拦截所有采集行为。

## 安装与维护

在本仓库的 Pop!_OS 用户环境中安装，需现有 [DAM](https://github.com/theonegis/linux-config-tweak/tree/main/cosmic)、顶栏中央的天气组件、Rust 工具链、libcosmic 构建依赖，以及 cosmic-panel、pipewire-bin、wireplumber、xdg-desktop-portal、xdg-desktop-portal-cosmic、systemd 和 flatpak。保留同仓库 cosmic-icon-fix 的图标解析源码。首次使用先更新 DAM，在本目录以桌面用户执行。

```sh
cargo fetch --locked
python3 -B maintain.py install
dam tasks
dam run privacy
dam logs privacy
```

安装会先测试和构建 Release 版，检查动态库后再发布。仅在中央列表有唯一可识别的天气组件时插入本项。DAM 在软件包变化后和定时检查时校验安装，按需使用本地源码和 Cargo 缓存离线重建。缓存缺失可重新运行上述安装步骤。维护不会改写顶栏顺序。

如已使用 [COSMIC Auto Build](../cosmic-auto-build/)，在其目录运行 `python3 -B install.py` 同步合成器补丁，执行 `dam run comp`，通过 `dam patches` 和 `dam logs comp` 核实构建结果。重新登录后加载新合成器。原版合成器下仍可使用其余检测来源。

`dam disable privacy` 仅暂停自动维护，`dam enable privacy` 恢复维护。运行 `python3 -B maintain.py disable` 会移除本项顶栏入口并停用监测及自动维护，保留程序、管理入口和合成器补丁。再次安装后可自行恢复已暂停的维护任务。

## 测试

```sh
cargo test --frozen --release
cargo build --frozen --release
python3 -B -m unittest
tests/smoke.sh
TEST_COMP="$HOME/.local/lib/blur-app-shell/cosmic-comp" tests/display.sh
```

前一项集成测试用独立 D-Bus、模拟 Portal 和无硬件路由的静音 PipeWire 源。后一项在 Xvfb 里启动打过补丁的合成器、用户版 cosmic-panel-ime 和测试客户端，验证画面捕获和单击弹窗。需要 Wayland 协议与开发文件、C 编译器、Xvfb、XTest、xwininfo、ImageMagick 和 Python Pillow。临时文件放在已忽略的 build 目录。
