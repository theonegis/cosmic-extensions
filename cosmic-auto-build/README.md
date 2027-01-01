# COSMIC 视觉测试工具

这里保留 DAM 的独立界面回归测试，不再下载或修改上游源码。在本目录运行 `python3 -B install.py` 同步测试入口和脚本。已有扩展的依赖维护由 [DAM](../cosmic-dam/backend/) 负责。面板首帧单独使用 [Panel Frost 回归测试](../cosmic-panel-frost/#隔离回归)。

## 原版核心程序诊断

运行 `touch ~/.config/cosmic-stock-core`，保存工作并重新登录。受管的 cosmic-comp、cosmic-panel 和 cosmic-files-applet 会使用 /usr/bin 下的程序。新版 DAM 合成器启动器在手势注入前识别此开关。此开关保留桌面设置、面板小程序、独立扩展及输入法。

恢复时运行 `unlink ~/.config/cosmic-stock-core` 并重新登录。切换不修改构建缓存或已启动的进程。升级安装时只迁移已知旧版启动片段。

## 视觉回归

安装器将 visual.py 和测试程序复制到用户目录。已安装 DAM 后首次用 `dam visual --baseline` 建立基准，其后运行 `dam visual`。也可直接执行 `python3 -B ~/.local/lib/cosmic-auto-build/visual.py`。依赖本机的 Xvfb、GTK、Pillow、X11 测试工具、ImageMagick、Wayland 协议和 C 编译环境，以及已安装的 Search Light、Switcher 与桌面组件。

使用临时目录、私有显示器和 D-Bus 测试搜索与切换器浮层、桌面重命名。由旧版本升级后需重建一次视觉基准。

运行 `python3 -B -m unittest test_visual` 可在没有真实桌面的情况下验证缺图、额外画面、分辨率变化、轻微噪声和局部黑角的判定。
