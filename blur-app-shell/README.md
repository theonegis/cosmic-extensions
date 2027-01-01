# Blur App Shell

在 **DAM → 常驻功能 → 应用与面板磨砂 → 打开设置** 搜索应用，开启磨砂并调整不透明度（20%–100%）。首次接入时，完全退出应用和后台进程，再从应用列表启动。通过扩展启动的窗口在下次重绘时读取新参数。未接入的进程无法事后接管。窗口没有匹配时可以添加 Wayland app_id 别名。

独立扩展读取原有的 `~/.config/blur-app-shell/rules.json`。系统主题决定模糊强度，原来的逐窗强度值保留。普通应用的不透明度影响整个窗口，文字和图标也会变淡。窗口原本有透明区域时可先试 100%。浮层单独调整底板，下次打开生效。

| 面板 | 默认不透明度 | 配置键 |
| --- | --- | --- |
| 应用程序 | 64% | `layer:cosmic-app-grid` |
| Search Light | 64% | `layer:cosmic-search-light` |
| Switcher 两种模式 | 88% | `layer:cosmic-switcher` |

## ChatGPT 窗口装饰

在 [DAM](../cosmic-dam/) 的「应用适配 → ChatGPT → ⋮」中单独设置，默认关闭。配置文件 `~/.config/blur-app-shell/controls-chatgpt` 只接受一行 `3`（最小化、最大化或还原、关闭）或 `2`（最小化、关闭）。恢复原样会移除此文件，保留与磨砂共用的启动入口。两项功能都关闭时，启动器直接执行原命令。

扩展以 `--app chatgpt` 与实际 Wayland 应用 ID 双重匹配。只接入当前版本主窗口声明的尺寸约束和客户端装饰，跳过子窗口、对话框、启动闪屏和全屏。用空输入区域的同步 `wl_subsurface` 跟随窗口几何与已确认的最大化状态。图标按默认缩放下每键 32 × 36 逻辑像素绘制，沿用原按钮的点击区域，底板不透明，可能与应用背景有色差。Wayland 未提供应用内部按钮数量和位置，切换登录状态时需手动选择相符布局。若显示不匹配，可在 DAM 恢复原样，或执行 `dam hub controls chatgpt off`。

## Warp 四角

Wayland 下，扩展只在 Warp 确认最大化或全屏后，用四块不接收输入的 9×9 逻辑像素底色补齐透明角，恢复浮动时移除。沿用原来的深青色，其他终端配色可能有色差。无需私有 libwayland 或改动 Warp。停用磨砂仍保留此功能，完全绕过可直接执行系统的 `/usr/bin/warp-terminal`。DAM 的 clients 任务负责扩展依赖检查。

## 启动闪屏

所有已接入应用默认跳过可识别的启动闪屏。扩展在有窗口内容时才决定是否发出磨砂和透明度请求，依据启动时的应用 ID、窗口标签、启动标题及无标题固定尺寸横向窗口等特征判断，不保存窗口标题，不抓取画面。主窗口正常显示后切换网页或文档不会因标题变化而撤销磨砂。

应用通过 Wayland 的 `xdg-decoration` 协商窗口装饰时，扩展从首次空提交起为识别出的闪屏请求关闭系统标题栏。同一窗口变为主界面后恢复应用最近的装饰偏好，未指定时恢复桌面默认值。有父窗口的子窗口、声明了 `xdg_dialog_v1` 的对话框和 `xdg_popup` 弹出菜单沿用原有装饰。实际模式由合成器决定。应用自绘的标题栏、系统阴影和圆角不受此请求控制。

独立闪屏关闭后，主窗口按原有规则显示。如果应用在同一个窗口中把启动标题改为正常标题或解除闪屏标记，扩展在下一次提交内容时重新判断。没有额外计时延迟。应用若直接在普通窗口内部绘制启动画面，而且不提供可区分的信息，仍可能被磨砂。无标题且尺寸固定的小窗口也可能被误判。

## 安装和迁移

需要已经安装的 [DAM](../cosmic-dam/)、Rust 2024 工具链、GTK 4.12 及以上开发库、Wayland 和 wayland-protocols 的 XML（含 alpha-modifier 和 ext-background-effect）。先核实当前 COSMIC 支持这两个协议。嵌套显示测试还需 C 编译器、wayland-scanner、libwayland-client 开发库、xdg-dialog 与 xdg-decoration 协议文件、Xvfb、D-Bus、PyGObject、GTK 4、Cairo、Pillow 和支持 winit 的系统合成器。

```sh
./build-native.sh
./build-settings.sh
cargo test --manifest-path native/Cargo.toml --target-dir build/native --release --locked
bash tests/settings.sh
bash tests/native.sh
# 确认目标应用在原版合成器上正常后再迁移
python3 -B install-native.py
dam patches
dam hub blur sync
```

迁移器面向使用本仓库 DAM 的桌面。它校验旧程序及补丁摘要，停用合成器的定时和路径维护，移除对应用户版程序、四个已安装补丁与构建记录。它保留原版系统程序、光标及手势启动逻辑，不改动正在运行的会话。**保存工作并注销重新登录** 后使用系统合成器。旧会话中已由旧合成器处理的窗口不会重复叠加效果。

原先的 Cube、分屏尺寸补发和 8 像素微移停用，保留工作区手势和按键组合。升级扩展时重新构建 Release 并运行 `install-native.py`。DAM 的 `clients` 任务在已安装组件缺少动态库时尝试重建，需要保留项目源码及构建依赖。

## 启动入口与兼容性

- 「常驻功能 → 应用与面板磨砂 → 更多操作 → 同步并检查」或 `dam hub blur sync` 只同步已开启规则的用户级 desktop 启动命令，保留参数、图标及操作。系统入口会在用户目录生成同名副本。浏览器和 Warp 的受管快捷键也可启动扩展。关闭单个规则或停用独立磨砂后，除 Warp 外，新启动的应用直接使用系统显示连接。遇到兼容问题可以运行 `touch ~/.config/blur-app-shell/disable-native` 后重新打开应用。
- 扩展为选中的应用提供私有 Wayland 连接，只对匹配规则的 xdg_toplevel 主表面请求 `wp_alpha_modifier_v1` 和 `ext_background_effect_manager_v1`，不读取屏幕像素。没有全桌面轮询。扩展随应用连接运行，子进程可能继承该连接。只转发编译时可识别的协议，依赖专用协议的功能需要单独验证。
- 原版嵌套桌面验证覆盖 Chrome、ChatGPT、Warp 和微信，使用隔离用户目录和条纹背景检测实际画面。未验证登录后的全部功能。Chrome 启用时优先用 Wayland。XWayland、Flatpak、D-Bus 激活和终端型 desktop 入口不在自动适配范围内。WPS 的 X11 设置保持原样。
- 启动器之外也可使用 `cosmic-native-blur --app google-chrome -- google-chrome-stable`。调试时可临时设置 `DAM_BLUR_TRACE=1` 查看窗口 ID 和请求状态。`--check` 仅检查配置，不检测实际画面。

## 只升级设置窗口

需要 GTK 4.12 或更新版本、Rust 和 Cargo。已安装的用户运行下列命令。设置程序与合成器可独立更新。

```sh
./build-settings.sh
bash tests/settings.sh
python3 -B install.py --ui-only
```

应用网格与搜索需同步更新 [cosmic-overlays](../cosmic-overlays/)。`--list` 列出应用和可管理的面板。测试使用私有显示器和临时配置目录。
