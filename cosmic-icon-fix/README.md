# COSMIC Icon Fix

[resolver.rs](resolver.rs) 供工作区预览和同仓库的 [cosmic-switcher](../cosmic-switcher/) 共用，覆盖 Super+Tab 应用列表和 Alt+Tab 窗口缩略图。其他桌面组件不会被注入或替换。

工作区预览现由 [Switcher](../cosmic-switcher/) 实现。通过 [Shell Kit](../cosmic-shell-kit/) 接管用户入口，沿用 12 逻辑像素圆角与动态工作区，停止下载或构建 cosmic-workspaces。

## 图标查找

打开预览或切换器时读取当前 COSMIC 图标主题，在后台按 XDG 搜索顺序扫描一次桌面文件。同名用户启动项优先，尊重 Hidden 标志。按桌面文件 ID、StartupWMClass、大小写不敏感的 ID 和类名、图标名匹配窗口。保留原始窗口 ID，不依赖窗口标题。

优先使用匹配项的 Icon 字段。支持本地绝对文件路径，也支持 [Unite App Icons](../unite-app-icons/) 写入的图标别名及 Colloid 主题图标。找不到时尝试应用 ID、图标库的继承主题和系统通用图标。没有安装 Unite 也可使用。下次打开预览或切换器时会重新读取图标名，已打开的窗口无需重启。若应用上报的标识与桌面文件和图标名称都不匹配，仍可能显示通用图标。

## 修复窗口 ID 和启动项名称不一致的问题

例如 Synology Drive 的窗口上报 `cloud-drive-ui`，启动项却是 `synology-drive.desktop`。确认这两个标识属于同一应用后，运行 `python3 bind-window.py synology-drive cloud-drive-ui`。该可选工具依赖 desktop-file-utils，仅为已有的用户启动项补充 `StartupWMClass`，保留原有命令、缩放和图标。遇到已有的不同绑定或符号链接会停止。原文件备份在 `$XDG_STATE_HOME/cosmic-icon-fix/`，默认位于 `~/.local/state/cosmic-icon-fix/`。如需撤销，删除该工具添加的那一行即可。

COSMIC Dock 在下次识别新窗口时可读取这条绑定。已存在的窗口可能需要关闭后重新打开。工具不会修改 Dock 固定项或重启同步进程。

## 验证

先运行 `make -C ../cosmic-switcher release`。使用 `tests/overview.sh` 检查三种模式的图标和窗口切换，`tests/rounded.sh` 检查大窗口画面更新和四角。测试在独立 Xvfb、COSMIC 和私有 D-Bus 会话内执行，依赖本机的 Colloid-Tabler 主题和微信启动项。运行 `python3 tests/audit.py <切换器测试程序路径> Colloid-Tabler` 可检查本机可见应用和 Unite 别名。路径见 Switcher 测试日志的 Running unittests 行。
