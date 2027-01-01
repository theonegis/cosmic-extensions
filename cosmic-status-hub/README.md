# COSMIC Status Hub

用 Rust 和 libcosmic 实现的顶栏托盘。复用 COSMIC 的 StatusNotifierWatcher，监听应用注册、退出、状态和图标变化，使用 D-Bus Menu 显示应用菜单。无需修改面板或合成器源码。

## 使用

- 左键点击顶栏的脉冲线图标展开托盘，每行最多 5 个图标。托盘与管理页的磨砂背景各自贴合面板边缘。悬停时不弹出名称气泡，需要查看应用名称时可打开「管理」。固定在顶栏的项目不在弹窗重复显示。
- 右键点击脉冲线或在弹窗里选择「管理」。图钉按钮用于固定或取消固定，眼睛按钮用于隐藏或重新显示，上下箭头调整顺序。悬停在图钉或眼睛上可查看操作名称。管理列表中的长名称默认单行省略。鼠标移到图标或名称上时原位展开全文，移开后恢复。隐藏不会退出应用，运行中的隐藏项仍在管理页。
- 在应用图标上按左键激活，右键打开菜单，中键执行应用提供的辅助操作，滚轮事件交给应用。仅有菜单的应用用左键也可展开。具体功能取决于应用提供的接口。
- 优先使用 Colloid-Tabler 应用图标。缺少匹配时使用应用上报的图像或主题图标。接收托盘事件时读取 Fcitx 当前引擎及 WowType 模式，使用内置的 [中](icons/zh.svg)、[A](icons/en.svg)、[US](icons/us.svg) 线框图标。其他引擎或读取失败时保留实时托盘图像，固定和隐藏设置由用户决定。

## 安装与验证

在 COSMIC 用户会话内执行。需要 Rust、Cargo、libcosmic 的开发依赖、Python 3、PyGObject、GTK 4、GdkPixbuf、Pillow 和 desktop-file-utils。顶栏使用 [Tabler 脉冲线](../cosmic-tabler-icons/assets/activity.svg)，[管理按钮](icons/) 使用同版本的 Tabler Icons 3.63.0 线框图标，许可见 [MIT 授权](../cosmic-tabler-icons/assets/LICENSE)。

```sh
cd cosmic-status-hub
cargo test --release --locked
cargo build --release --locked
python3 -B -m unittest test_install
./install.py --stage
~/.local/bin/cosmic-status-hub --probe
./install.py --activate
```

`--stage` 部署程序和图标，不改变顶栏。首次安装复制已有排序、固定列表和入口方向到 `~/.config/cosmic/local.cosmic.StatusHub/v1/`。重装保留当前设置。`--probe` 只读检查托盘项目、图标来源和菜单条数。`--activate` 原位替换已有的第三方入口，没有旧入口时添加到右侧。无参数执行安装和切换。安装器不卸载其他应用。

## DAM 自动维护

安装或更新本仓库的 [DAM](../cosmic-dam/) 后，可在「顶栏组件」中加载或移除「状态中心」。应用安装、升级或卸载后，DAM 的扫描任务增量更新图标缓存。系统库升级和定时检查复用「桌面组件依赖检查」，缺少动态库时尝试从已提交的源码重新构建并验证 Release 程序，在下次启动时生效。无需新增常驻维护进程。

```sh
dam run clients
dam logs clients
```
