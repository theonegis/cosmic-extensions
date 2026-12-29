# COSMIC 合成器、文件管理器和面板自动维护

在已有 blur-app-shell、cosmic-window-state、quicklook 与 DAM 的用户环境中运行 `python3 -B install.py`。安装器只接受已知启动器，保留光标、手势和系统回退入口。原启动器首次备份在 `~/.local/lib/cosmic-auto-build/previous/`。项目中的补丁有变动时重新运行安装器以同步到用户目录。日常运行不依赖本仓库。

文件管理器任务同时构建、校验和发布 `cosmic-files` 和 `cosmic-files-applet`。两者共用 Quick Look 和默认应用补丁，任一程序校验失败时两个入口都回退。桌面图标进程需在重新登录或重启该进程后加载新版本。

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
