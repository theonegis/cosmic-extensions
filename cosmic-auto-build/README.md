# COSMIC 合成器、文件管理器和面板自动维护

在已安装 blur-app-shell、quicklook 和 DAM 的用户环境中运行 `python3 -B install.py`。安装器只接受已知启动器，保留光标、手势和系统入口，常规更新不保留旧副本。项目补丁更新后重新运行安装器同步到用户目录。日常运行不依赖本仓库。

合成器包含[逐个应用磨砂](../blur-app-shell/app-blur.patch)、 [分屏尺寸重试](../cosmic-window-state/snap-size.patch)、[工作区 Cube](../blur-app-shell/workspace-cube.patch) 和[浮动窗口微移](../cosmic-window-state/nudge.patch)。最大化记忆复用 [Switcher](../cosmic-switcher/)。[隐私监测](../cosmic-privacy/) 由 `dam run privacy` 独立维护。

这四项是源码补丁。DAM 将需要的补丁一起应用到与系统版本匹配的源码副本上，编译一次，生成 `~/.local/lib/blur-app-shell/cosmic-comp`。登录时启动器选择通过校验的用户版，保留 `/usr/bin/cosmic-comp` 原版。系统包版本、构建脚本和补丁都没变且校验通过时，维护检查会跳过编译。调整应用磨砂参数无需重新编译。

## 横向工作区切换

横向布局下仅四指左右滑动及松手回弹使用立体效果。独占全屏进出、键盘快捷键和其他非手势操作直接切换工作区。原有手势和快捷键配置保持不变。

安装更新后，保存工作并重新登录。若希望仅恢复原来的平移效果，创建空文件 `~/.config/disable-workspace-cube`，重新登录即可。移除此文件并重新登录可恢复立体切换。此开关不改变其他合成器补丁，也不触发重新编译。`dam patches` 显示的是已编入的补丁，实际显示还取决于开关和工作区方向。

## 系统升级后如何判定

`dam patches` 显示四个核心程序的校验结果、每个补丁的用途与本次构建决定。也可运行 `python3 -B ~/.local/lib/cosmic-auto-build/maintain.py --status`。定制版就绪后，启动开关仍有优先权。

| 类型 | 独立条件 |
| --- | --- |
| 功能定制 | Cube 只参与合成器。桌面菜单、图标布局和重命名键位只参与桌面图标。Peek 只参与普通窗口。 |
| Bug 修复 | 文字输入、弹窗首帧和默认应用分别判定。文件窗口与桌面的打开方式各自测试。 |
| 本地兼容 | 分屏尺寸重试检查 Wayland 窗口提交的尺寸。重命名焦点修复只参与桌面图标。 |

每次重建从版本一致的原始源码开始。按依赖顺序逐项做正反向无模糊匹配。只有原始上下文匹配才应用，只有完整反向匹配才认定已有同样改动。两个方向同时匹配或都不匹配时停止该组件的构建，查看对应维护日志。所有规则均由上游满足时，保留可校验的原版记录，停止编译并交还系统启动。升级或回退到另一版本后重新判定。

默认应用另有行为对照。重建时在隔离的 Xvfb、D-Bus 和临时用户目录内测试原版。原版通过时，即使内部写法不同也会试着省略这项修复，再测试带其他定制的候选程序。已获得明确对照结果时，候选程序必须通过才能发布。虚拟显示或依赖不可用时只使用源码证据。安装器在系统缺少 Xvfb 时可复用已下载的本地测试工具。面板和合成器的源码对照无法证明任意改写后的视觉等价性，不能确认时仍需人工复核。

`python3 -B -m unittest` 包含对照测试。存在本机对应版本的缓存源包时，`test_sources.py` 会检查每个补丁在原始上下文上能应用，并验证模拟上游完整合入后能暂停。该测试只写临时目录。

## 文件管理器和桌面图标

`dam run files` 仍只占用一个维护任务。先构建桌面图标，再检查普通窗口。两者分别从同一发行版源包开始，各自校验和发布。任一构建失败，另一个仍可继续维护。两者共享 `default-open.patch` 的文件关联修复。桌面单独使用 `desktop.patch`，保留空格重命名、右键添加组件、图标布局和输入焦点。普通窗口保留 Peek 预览。校验记录分别为 `files-applet.json` 和 `files.json`。

使用 DAM 时，停用「文件管理器补丁」会让维护任务跳过普通窗口，继续维护桌面图标。只回退普通窗口也可创建 `~/.config/disable-cosmic-files-window`，只回退桌面图标可创建 `~/.config/disable-cosmic-desktop-icons`。原有的 `disable-cosmic-quicklook` 仍会同时禁用两项。移除相应标记即可恢复。程序下次启动时生效，桌面图标一般需重新登录。

## 浮层磨砂

[面板磨砂](../blur-app-shell/) 由应用网格、搜索和切换器通过 Wayland 请求。开关和不透明度不参与构建判定，强度沿用系统主题。

## 面板

已安装 [COSMIC Panel IME](../cosmic-panel-ime/) 的用户可以用同一条安装命令接入 `panel` 任务。安装器只接管本项目的独立版或受管版面板启动器。若未安装或使用其他启动器，现有设置保持不变。

面板任务按已安装的 `cosmic-panel` 源包版本构建，分别检查 `cosmic-panel-ime.patch` 的输入转发和 `popup-frame.patch` 的弹窗首帧修复。成功后在下次登录或面板自然重启时加载。维护期间不主动退出面板、Dock 或通知进程。执行 `dam run panel` 检查，`dam logs panel` 查看日志，`dam disable panel` 或 `dam enable panel` 暂停或恢复自动维护。创建 `~/.config/disable-cosmic-panel-ime` 会让启动器直接使用系统面板。

## 原版核心程序诊断

运行 `touch ~/.config/cosmic-stock-core`，保存工作并重新登录。受管的 cosmic-comp、cosmic-panel、cosmic-files 和 cosmic-files-applet 会使用 /usr/bin 下的程序。新版 DAM 合成器启动器在手势注入前识别此开关。正常模式下，如果合成器校验失败，也会在进入系统版前清除本地 drag.so 和 libinput 预加载。此开关保留桌面设置、面板小程序、独立扩展及输入法。

恢复时运行 `unlink ~/.config/cosmic-stock-core` 并重新登录。切换不修改构建缓存或已启动的进程。升级安装时只迁移已知旧版启动片段。

## 维护与回退

复用 cosmic-local-build@ 的路径、登录检查和六小时定时器。新版 DAM 统一接收 dpkg 变更，按软件包分发构建通知。所有实例用同一把文件锁串行构建。需要 APT 源码索引、可用的同版本原生 tar.xz 源包、Rust stable 和原项目构建依赖。合成器缺少的开发库按原项目方法解到临时目录。补丁禁止模糊匹配，文件管理器按锁文件选择已有的 zbus 6，Cargo 用随包的 vendor.tar 和 --frozen 离线编译。

启动器核对包版本、补丁、构建脚本和二进制文件元数据。维护任务还会检查 SHA-256 和动态链接。重建开始前移除就绪记录，构建后复查源码版本和补丁，再原子替换程序并写入就绪记录。下载、打补丁、编译或验证失败时下次启动使用 /usr/bin 原版，后续触发会重试。已运行的进程保持不变，合成器下次登录加载，文件管理器需重新启动进程。没有运行时崩溃监控。

用 `dam tasks` 查看状态，`dam run comp` 或 `dam run files` 手动检查，`dam logs comp` 或 `dam logs files` 查看日志。暂停任务用 `dam disable comp` 或 `dam disable files`，恢复用对应的 enable。暂停不会禁用已校验的程序。创建 `~/.config/disable-blur-app-shell` 或 `~/.config/disable-cosmic-quicklook` 可让相应启动器直接使用系统版，移除标志即可恢复。卸载单项定制前先暂停对应任务。

在本目录运行 `python3 -B -m unittest` 测试版本变化、构建失败、重试、安装后损坏和启动器回退。测试使用临时 HOME，不会启动真实桌面。

## 视觉回归

安装器将 visual.py 和白名单内的测试程序复制到用户自动构建目录。它们不参与正式程序的构建摘要。已安装 DAM 后首次用 `dam visual --baseline` 建立基准，其后运行 `dam visual`。也可直接执行 `python3 -B ~/.local/lib/cosmic-auto-build/visual.py`。依赖本机的 Xvfb、GTK、Pillow、X11 测试工具、ImageMagick、Wayland 协议和 C 编译环境，以及已安装的 Search Light、Switcher 与桌面组件。

使用临时目录、私有显示器和 D-Bus 测试搜索与切换器浮层、桌面重命名。由旧版本升级后需重建一次视觉基准。

运行 `python3 -B -m unittest test_visual` 可在没有真实桌面的情况下验证缺图、额外画面、分辨率变化、轻微噪声和局部黑角的判定。
