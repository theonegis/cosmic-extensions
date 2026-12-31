# COSMIC Icon Fix

[resolver.rs](resolver.rs) 供工作区预览和同仓库的 [cosmic-switcher](../cosmic-switcher/) 共用，覆盖 Super+Tab 应用列表和 Alt+Tab 窗口缩略图。其他桌面组件不会被注入或替换。

为 Pop!_OS 26.04 的 [cosmic-workspaces](https://github.com/pop-os/cosmic-workspaces-epoch) 添加工作区预览图标补丁。基于发行版源码包 `1.12.0~1797368872~26.04~2d64914`，许可证见 LICENSE。默认安装不修改桌面启动项、图标主题、快捷键或窗口布局。

## 工作区预览圆角

[rounded-previews.patch](rounded-previews.patch) 把 COSMIC 普通窗口预览的图像、磨砂区域和焦点框对齐到 12 个逻辑像素的圆角。窗口画面使用共享内存帧和 iced 纹理裁剪。对于至少 2 MiB 的 RGBA 帧，绘制前先在当前显示器的渲染器上完成纹理上传，避免连续更新时只剩下磨砂背景。高分辨率动态窗口会增加复制和等待开销。顶部工作区缩略图保留原有的显示路径。遇到非标准旋转、仅支持 DMA 的窗口捕获或纹理分配失败时，回退到原生显示，可能仍显示直角。

把下方窗口拖到顶部最后一张空白工作区缩略图内，系统会自动补充一个空白工作区。最右侧没有缩略图的背景区域不接受放置。点击图钉可以固定工作区。补丁不更改拖放和自动回收规则。

## 图标查找

打开预览或切换器时读取当前 COSMIC 图标主题，在后台按 XDG 搜索顺序扫描一次桌面文件。同名用户启动项优先，尊重 Hidden 标志。按桌面文件 ID、StartupWMClass、大小写不敏感的 ID 和类名、图标名匹配窗口。保留原始窗口 ID，不依赖窗口标题。

优先使用匹配项的 Icon 字段。支持本地绝对文件路径，也支持 [Unite App Icons](../unite-app-icons/) 写入的图标别名及 Colloid 主题图标。找不到时尝试应用 ID、图标库的继承主题和系统通用图标。没有安装 Unite 也可使用。下次打开预览或切换器时会重新读取图标名，已打开的窗口无需重启。若应用上报的标识与桌面文件和图标名称都不匹配，仍可能显示通用图标。

## 修复窗口 ID 和启动项名称不一致的问题

例如 Synology Drive 的窗口上报 `cloud-drive-ui`，启动项却是 `synology-drive.desktop`。确认这两个标识属于同一应用后，运行 `python3 bind-window.py synology-drive cloud-drive-ui`。该可选工具依赖 desktop-file-utils，仅为已有的用户启动项补充 `StartupWMClass`，保留原有命令、缩放和图标。遇到已有的不同绑定或符号链接会停止。原文件备份在 `$XDG_STATE_HOME/cosmic-icon-fix/`，默认位于 `~/.local/state/cosmic-icon-fix/`。如需撤销，删除该工具添加的那一行即可。

COSMIC Dock 在下次识别新窗口时可读取这条绑定。已存在的窗口可能需要关闭后重新打开。工具不会修改 Dock 固定项或重启同步进程。

## 从旧版迁移

已安装 `cosmic-workspaces-icons` 时，在 `cosmic-icon-fix` 目录运行 `./install.sh --migrate` 即可更名，无需重编译或注销。脚本校验旧启动器，迁移用户级程序、版本文件、历史备份和常规停用标记，保留 COSMIC 调用的 `~/.local/bin/cosmic-workspaces` 命令名。若旧启动器已被修改或目标目录冲突，脚本会停止。迁移本身不会重装切换器，也不写入快捷键或主题配置。

## 构建及安装

需要 Rust stable、APT 源码索引、patch、pkg-config 和对应版本的 cosmic-workspaces 构建依赖。切换器已通过 Desktop Appearance Manager（DAM）安装时，可在本目录运行 `./install-both.sh` 构建测试并安装两个组件。此脚本会先迁移旧版。切换器会读取 CosmicTheme 的深浅模式和 v2 图标主题，缺少配置时采用 libcosmic 的默认值。脚本调用 Switcher 的 DAM 更新入口，仅更新 Release 程序和对应校验值。验证失败时自动回退。

只需要工作区补丁时，运行以下命令。

```sh
./build.sh
./install.sh
```

构建脚本使用与安装版本对应的发行版源包，核对 SHA-256 和变更日志后，在临时目录应用两项补丁，使用包内 vendor 依赖离线编译。首次基准版本固定摘要，之后的版本从 APT 源码索引读取摘要。

本机需先安装带有 [workspaces 任务的 DAM](https://github.com/theonegis/linux-config-tweak/tree/main/cosmic)。首次安装会启用软件包变动检查和每 6 小时补查，重装保留已暂停的维护开关。使用 `dam run workspaces`、`dam logs workspaces`、`dam patches` 检查。构建任务使用用户目录的脚本及补丁副本，失败时保留旧文件。使用 `dam disable workspaces` 暂停自动维护。升级后新程序在下一次启动工作区预览进程时加载。

安装在 ~/.local/lib/cosmic-icon-fix，通过 ~/.local/bin/cosmic-workspaces 启动。会话 PATH 需优先使用 ~/.local/bin。启动器检测到系统版本变化时自动回退到 /usr/bin/cosmic-workspaces。安装或回退后重新启动工作区预览进程或重新登录即可生效。

## 验证与回退

- 运行 `tests/rounded.sh` 在隔离的 1280×800 显示器检查四角、拖放及动态创建工作区，需要用户版合成器、Xvfb、XTest、xwininfo、ImageMagick 和 Python Pillow。
- 运行 `tests/rounded.sh --large` 在隔离的 2560×1600 桌面打开 2240×1360 动态窗口，核对预览两侧的颜色和后续画面更新。需要支持 XCB 的 Pillow。
- 运行 `tests/migration.sh` 在临时用户目录验证迁移、重复执行、冲突保护和移除入口。
- 构建时运行匹配顺序、别名与路径测试。运行 `tests/overview.sh` 可在嵌套 COSMIC、Xvfb 和私有 D-Bus 中用模拟窗口测试微信、文本编辑器和刷新逻辑。该集成测试针对本机 Colloid、Unite 图标和用户启动项，依赖相邻 blur-app-shell 的 Xvfb 环境、Python GTK 4 和 ImageMagick。
- 运行 `python3 tests/audit.py <Rust测试程序路径> Colloid Colloid-Dark` 可在本机按可见启动项 ID 和已声明的 StartupWMClass 进行静态验证，并比对 Unite 托管的文件。测试程序路径见构建日志的 Running unittests 行。实际窗口 ID 可能与桌面文件 ID 不同。
- 创建 `~/.config/disable-cosmic-icon-fix` 可暂时切回系统版。运行 `./install.sh --remove` 移走本项目的启动入口，保留用户级二进制以便恢复。若设置了 XDG_CONFIG_HOME，停用标记应放在对应目录。
- 运行 `tests/overview.sh --switcher` 在同样的隔离环境中测试两种切换模式、重复预览和修饰键释放。`tests/audit.py` 同样支持切换器的 Rust 测试程序。
- 如需单独升级切换器，运行 `make -C ../cosmic-switcher update`。保留首次安装时的卸载清单。
