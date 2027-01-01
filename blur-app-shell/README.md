# Blur App Shell

在 DAM 打开「按需工具 → 应用与面板磨砂」或运行 `~/.local/bin/blur-app-shell`。设置工具使用 Rust 和 GTK 4。搜索应用，选择磨砂、玻璃或自定义，打开该应用开关。强度范围 1–14，窗口不透明度 20%–100%。设置自动保存，可添加 Wayland app_id 或 X11 WM_CLASS 别名。普通应用降低不透明度会连文字一起变淡，已有透明背景的应用建议先试 100%。三个浮层独立调节底板不透明度，下次打开生效。

| 面板 | 默认不透明度 | 配置键 |
| --- | --- | --- |
| 应用程序 | 64% | `layer:cosmic-app-grid` |
| Search Light | 64% | `layer:cosmic-search-light` |
| Switcher 两种模式 | 88% | `layer:cosmic-switcher` |

浮层通过 Wayland 请求背景效果，强度由主题决定。普通窗口由合成器读取 `~/.config/blur-app-shell/rules.json`，忽略所有 `layer:` 规则。安装新版合成器后需重新登录一次，后续修改自动生效。窗口的圆角、阴影、描边和标题栏由系统与应用处理。

## 只升级设置窗口

需要 GTK 4.12 或更新版本、Rust 和 Cargo。已安装的用户运行下列命令。设置程序与合成器可独立更新。

```sh
./build-settings.sh
bash tests/settings.sh
python3 -B install.py --ui-only
```

应用网格与搜索需同步更新 [cosmic-overlays](../cosmic-overlays/)。`--list` 列出应用和可管理的面板。测试使用私有显示器和临时配置目录。

## 合成器构建与安装

首次独立安装时，在本目录执行 `./build-settings.sh`、`./build.sh` 和 `python3 -B install.py`。构建脚本校验发行版源码并应用 [普通应用磨砂](app-blur.patch)、[分屏修复](../cosmic-window-state/snap-size.patch)、[工作区 Cube](workspace-cube.patch) 与[浮动窗口微移](../cosmic-window-state/nudge.patch)。保留原安装路径便于 DAM 和手势启动器复用。需要匹配脚本版本的 cosmic-comp 源码包和 Rust 构建环境。

已接入 [DAM 自动维护](../cosmic-auto-build/) 的安装只通过其安装器同步合成器配方，运行 `dam run comp` 和 `dam patches`，校验通过后重新登录。无需为磨砂设置重编合成器。通过 `bash tests/panels.sh` 检测搜索和切换面板的磨砂。

## 横向工作区立方体

[workspace-cube.patch](workspace-cube.patch) 为横向工作区增加双面立方体切换。仅四指左右滑动触发立体效果，沿用 COSMIC 的手势进度、松手回弹和取消逻辑。DAM 进入或退出独占全屏工作区、快捷键和其他非手势切换直接到达目标工作区，不播放旋转或平移。相邻两面的接缝随角度移动，外侧略微变暗、向后收缩。顶栏、Dock 所在的顶层、置顶到所有工作区的窗口和光标保持平面。手势方向和快捷键仍由现有配置决定。

每个参与切换的显示器只在过渡期间使用两张显卡纹理，分别合成起点和目标工作区的窗口、弹窗及底层背景。长时间拖动时最多每 450 毫秒刷新一次画面，窗口内的视频可能短暂停帧。切换结束后恢复正常实时绘制，释放缓存。两张 3120×2080 的 RGBA 纹理约占 49.5 MiB，另有驱动及磨砂处理开销。无独立常驻服务。

垂直布局、锁屏、工作区总览、桌面放大和移动窗口时保留系统绘制方式。着色器或离屏缓冲不可用时沿用平移。使用 DAM 的合成器组合构建会自动包含这项补丁，独立构建也通过 `./build.sh` 应用。更新后保存工作并重新登录，不要在当前会话中强行结束合成器。

只关闭立方体时，在当前用户的配置目录创建停用标记，再重新登录。

```sh
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}"
touch "${XDG_CONFIG_HOME:-$HOME/.config}/disable-workspace-cube"
```

移除该标记并重新登录即可恢复。停用立方体不影响现有磨砂、窗口记忆和触控板手势。

运行 `tests/cube.sh` 在隔离的嵌套 COSMIC 中检查键盘左右切换时没有透视形变或平移。设置 `TEST_WINDOW_SERVICE="$HOME/.local/lib/desktop-appearance-manager/previous-window"` 可同时检查 Super+F 进入独占工作区并返回。运行 `FLAT=1 tests/cube.sh` 验证关闭效果后恢复系统平移。可通过 `TEST_COMP` 指向组合构建的候选程序。在打好补丁的源码目录运行 `cargo test --release --frozen --lib backend::render::cube::tests` 检查手势、松手和透视几何。依赖 Xvfb、XTest、xwininfo、GTK 4、Python GI 和带 XCB 支持的 Pillow。
