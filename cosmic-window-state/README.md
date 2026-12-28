# COSMIC 窗口状态记忆

本机使用的 cosmic-comp 补丁，基于 [blur-app-shell](../blur-app-shell/) 的构建环境，保留磨砂和标题栏字体补丁。适配 cosmic-comp 0.1~1798052684~26.04~2b5c481。

普通浮动窗口关闭时，按 Wayland app_id 或 XWayland WM_CLASS 的 class 保存位置、宽高、最大化标记。下次打开时，将普通窗口限制在当前显示器的可用区域内。若上次为最大化，再执行最大化，并保留还原时的普通尺寸。同一标识的多个窗口共用最后关闭的普通窗口记录。自动平铺工作区仍尊重平铺布局，浮动例外可以恢复。

不记录文档和标题。不处理无标识窗口、COSMIC 识别为对话框或固定尺寸的窗口、窗口堆叠以及全屏演示。不会恢复最小化、工作区和显示器选择。应用若在打开后主动请求调整窗口，最终状态可能不同。强制结束会话不能保证写入最后的状态。

## 数据

默认路径为 `~/.local/state/cosmic-window-state/<应用标识>.state`，如设置了 XDG_STATE_HOME 则使用相应目录。特殊字符经过编码。每行五个整数依次为 x、y、宽、高和最大化标记。关闭该应用后移走对应文件可重置。若没有新记录，四个 Ely 应用会尝试读取旧目录 cosmic-ely-windows 中的同名记录，彻底重置时也需移走旧记录。

## 本机构建与测试

执行 `./build.sh` 复用相邻 blur-app-shell 的源码工作目录。legacy-ely.patch 用于撤销旧版专用补丁。运行 `./test.sh` 会在私有 Xvfb、D-Bus 和临时 HOME 内测试 GTK 主窗口、模态窗口、固定窗口、XWayland 下的 XTerm（可用时）及四个 Ely 应用（已安装时）。依赖已有的 blur-app-shell 测试环境。

已安装 blur-app-shell 启动器的机器可以运行 `./install.sh` 安装，或用 `./install.sh --rollback` 回退到首次安装通用补丁前的合成器。安装与回退均需注销后重新登录。系统 cosmic-comp 版本不匹配时，现有启动器会回退至系统版本。
