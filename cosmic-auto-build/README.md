# COSMIC 合成器、文件管理器和面板自动维护

在已有 blur-app-shell、cosmic-window-state、quicklook 与 DAM 的用户环境中运行 `python3 -B install.py`。安装器只接受已知启动器，保留光标、手势和系统回退入口。原启动器首次备份在 `~/.local/lib/cosmic-auto-build/previous/`。项目中的补丁有变动时重新运行安装器以同步到用户目录。日常运行不依赖本仓库。

## 文件管理器和桌面图标

`dam run files` 仍只占用一个维护任务。先构建桌面图标，再检查普通窗口。两者分别从同一发行版源包开始，各自校验和发布。任一构建失败，另一个仍可继续维护。两者共享 `default-open.patch` 的文件关联修复。桌面单独使用 `desktop.patch`，保留空格重命名、右键添加组件、图标布局和输入焦点。普通窗口保留 Peek 预览。校验记录分别为 `files-applet.json` 和 `files.json`。

只回退普通窗口可创建 `~/.config/disable-cosmic-files-window`，只回退桌面图标可创建 `~/.config/disable-cosmic-desktop-icons`。原有的 `disable-cosmic-quicklook` 仍会同时禁用两项。移除相应标记即可恢复。程序下次启动时生效，桌面图标一般需重新登录。

## 浮层磨砂

默认沿用主题。仅当 `~/.config/blur-app-shell/rules.json` 中显式启用了 Search Light 或 Switcher 的独立浮层规则时，下一次维护才会加入 `panel-blur.patch`。规则变化不会立即使已验证的合成器失效。首次启用或最后一条规则停用后，可执行 `dam run comp` 并在构建成功后重新登录。普通应用的磨砂规则独立生效。

## 面板

已安装 [COSMIC Panel IME](../cosmic-panel-ime/) 的用户可以用同一条安装命令接入 `panel` 任务。安装器只接管本项目的独立版或受管版面板启动器。若未安装或使用其他启动器，现有设置保持不变。

面板任务按已安装的 `cosmic-panel` 源包版本构建，用一个补丁同时保留 Wayland 中文输入转发和弹窗首帧修复。成功后在下次登录或面板自然重启时加载。维护期间不主动退出面板、Dock 或通知进程。执行 `dam run panel` 检查，`dam logs panel` 查看日志，`dam disable panel` 或 `dam enable panel` 暂停或恢复自动维护。创建 `~/.config/disable-cosmic-panel-ime` 会让启动器直接使用系统面板。

## 原版核心程序诊断

运行 `touch ~/.config/cosmic-stock-core`，保存工作并重新登录。受管的 cosmic-comp、cosmic-panel、cosmic-files 和 cosmic-files-applet 会使用 /usr/bin 下的程序。新版 DAM 合成器启动器在手势注入前识别此开关。正常模式下，如果合成器校验失败，也会在进入系统版前清除本地 drag.so 和 libinput 预加载。此开关保留桌面设置、面板小程序、独立扩展及输入法。

恢复时运行 `unlink ~/.config/cosmic-stock-core` 并重新登录。切换不修改构建缓存或已启动的进程。升级安装时只迁移已知旧版启动片段。

## 维护与回退

复用 cosmic-local-build@ 的 dpkg 状态监听、登录检查和六小时定时器。所有实例用同一把文件锁串行构建。需要 APT 源码索引、可用的同版本原生 tar.xz 源包、Rust stable 和原项目构建依赖。合成器缺少的开发库按原项目方法解到临时目录。补丁禁止模糊匹配，文件管理器按锁文件选择已有的 zbus 6，Cargo 用随包的 vendor.tar 和 --frozen 离线编译。

启动器核对包版本、补丁、构建脚本和二进制文件元数据。维护任务还会检查 SHA-256 和动态链接。重建开始前移除就绪记录，构建后复查源码版本和补丁，再原子替换程序并写入就绪记录。下载、打补丁、编译或验证失败时下次启动使用 /usr/bin 原版，后续触发会重试。已运行的进程保持不变，合成器下次登录加载，文件管理器需重新启动进程。没有运行时崩溃监控。

用 `dam tasks` 查看状态，`dam run comp` 或 `dam run files` 手动检查，`dam logs comp` 或 `dam logs files` 查看日志。暂停任务用 `dam disable comp` 或 `dam disable files`，恢复用对应的 enable。暂停不会禁用已校验的程序。创建 `~/.config/disable-blur-app-shell` 或 `~/.config/disable-cosmic-quicklook` 可让相应启动器直接使用系统版，移除标志即可恢复。卸载单项定制前先暂停对应任务。

在本目录运行 `python3 -B -m unittest` 测试版本变化、构建失败、重试、安装后损坏和启动器回退。测试使用临时 HOME，不会启动真实桌面。
