# Blur App Shell

在 **DAM → 常驻功能 → 应用与面板磨砂 → 打开设置** 搜索应用，开启磨砂并调整不透明度（20%–100%）。首次接入时，完全退出应用和后台进程，再从应用列表启动。通过扩展启动的窗口在下次重绘时读取新参数。未接入的进程无法事后接管。窗口没有匹配时可以添加 Wayland app_id 别名。

独立扩展读取原有的 `~/.config/blur-app-shell/rules.json`。系统主题决定模糊强度，原来的逐窗强度值保留。普通应用的不透明度影响整个窗口，文字和图标也会变淡。窗口原本有透明区域时可先试 100%。浮层单独调整底板，下次打开生效。

| 面板 | 默认不透明度 | 配置键 |
| --- | --- | --- |
| 应用程序 | 64% | `layer:cosmic-app-grid` |
| Search Light | 64% | `layer:cosmic-search-light` |
| Switcher 两种模式 | 88% | `layer:cosmic-switcher` |

## 主窗口装饰

在 [DAM](../cosmic-dam/) 的「应用适配 → 应用名称 → ⋮」中选择「窗口装饰 · 主窗口三键」或「窗口装饰 · 恢复原样」。五个应用共用一套三键规则。只有单独开启、启动入口与窗口应用 ID 一致、尺寸和装饰方式符合主窗口条件时才会绘制。单独启用磨砂、相同窗口尺寸或相似的应用名都不会触发三键覆盖。首次接入或更新扩展后需完全退出对应应用并从应用列表重新启动。已接入新版的窗口在下次重绘时读取开关。恢复原样保留磨砂设置和共用启动入口。

| 应用 | 命令中的应用 ID | 按键间距（逻辑像素） |
| --- | --- | --- |
| ChatGPT | `chatgpt` | 32 |
| 微信 | `wechat` | 44 |
| RSCode | `com.rokartur.rscode` | 46 |
| 腾讯会议 | `wemeetapp` | 32 |
| FlClash | `com.follow.clash` | 46 |

FlClash 保留置顶键。启用时也会接入已有的标准登录自启动命令 `/opt/FlClash/FlClash`，关闭时还原该命令。不会新建自启动项、改变启用状态或修改网址处理程序。若 FlClash 重建了自启动文件，可重新执行 `dam hub controls com.follow.clash 3`。

执行 `dam hub controls wechat 3` 启用，或执行 `dam hub controls wechat off` 恢复原样。将 `wechat` 换成表中的 ID 即可管理其他应用。配置位于 `~/.config/blur-app-shell/controls-<应用 ID>`。旧版 ChatGPT 登录页两键配置暂停生效，保留原文件，用户可切换到三键或恢复原样。

扩展在同步的 `wl_subsurface` 上绘制三个直径 22 逻辑像素的圆形按钮。黑色符号下方常驻浅灰圆底，悬停时圆底变深，关闭键变为浅红色。圆外区域透明。浮层的输入区域为空，应用继续处理点击、拖动和触摸，也能自行绘制悬停和按下效果。无需截屏、读取窗口像素或轮询。

**需要保持磨砂连续、只在悬停时显示圆底时，请选择「恢复原样」。** 当前五种布局都使用常驻圆底遮挡原图标。ChatGPT、RSCode 和 FlClash 的矩形高亮可露在圆底外。移除圆底会露出原图标，遮盖整条按钮区又会挡住磨砂背景。

开关变化在主窗口表面下次提交时生效。部分应用只重绘子表面，移动鼠标可能不足以刷新。若旧浮层仍在，可最大化再还原窗口，或在方便时完全退出应用并重新打开。

只适用于原生 Wayland。启动入口与窗口应用 ID 必须同时匹配，扩展还检查尺寸约束和装饰方式，跳过已识别的登录页、固定大小窗口、子窗口、对话框、启动闪屏和全屏。Wayland 没有提供应用内部按钮的位置和登录状态，默认布局以当前版本为准。应用更新、非默认界面缩放或自定义标题栏可能导致未匹配或笔画错位，此时可对该应用选择「恢复原样」。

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
