# COSMIC Search Light

为 COSMIC 桌面做的独立 Wayland 搜索浮层。交互参考 [Search Light 的 Spotlight 分支布局](https://github.com/theonegis/gnome-extensions/tree/main/search-light)。使用 Rust、GTK 4 和 gtk4-layer-shell，从 COSMIC 当前主题读取明暗模式、强调色、字体和图标。面板使用合成器提供的实时背景模糊，内容和图标保持清晰。

按 **Alt+Space** 打开或收起 Search Light。**Super+Space** 打开 [COSMIC App Grid](../cosmic-app-grid/)，单按 **Super** 和 **Super+/** 已禁用。搜索面板只使用一层磨砂底色，面板外的桌面不再变暗。用户服务 `cosmic-search-light.service` 随图形会话启动，在后台准备搜索界面与应用目录，按快捷键通过 D-Bus 显示。收起后会终止未完成的文件查询、清空输入并重置搜索范围。应用目录变更时自动刷新。搜索在本机完成，不保存查询记录。

![应用搜索](preview.png)

## 常用应用

按 **Alt+Space** 后，空搜索框下按近期搜索频率动态显示最多 7 个应用。单击即可启动，也可以用 ↑ ↓ 选择、回车打开。输入文字时切换为正常搜索，清空文字后回到常用列表。仅「全部」和「应用」范围显示此列表，列表过长时可滚动。

按 **Tab** 或点击搜索框左侧图标，在底部「常用应用数量」用 **− / +** 或 **← / →** 调整为 0–50 个，修改自动保存。按 Tab 或 Esc 返回。设为 0 会隐藏列表并暂停记录，原有统计保留。

- 输入关键词后，点击或回车成功打开某个应用，计为一次有效搜索。每次计 1 分，过去的分数每 7 天减半。直接点击常用应用、只输入文字或浏览结果不会增加分数。
- 没有记录时只显示搜索框。搜索过的应用不足 7 个时按实际数量显示，超过 7 个时按得分动态取前 7 名。Dock 固定项不参与排序，已卸载的应用会自动跳过。
- 默认配置文件为 `~/.config/cosmic-search-light/frequent-count`。统计文件为 `~/.local/state/cosmic-search-light/frequent.json`，只保存应用 ID、权重和上次从搜索结果启动的时间。收起搜索面板后删除此统计文件即可清空记录。搜索词、文件、设置子页、命令和计算内容均不记录。

## 操作

搜索结果和常用应用列表沿用[应用网格](../cosmic-app-grid/)的滚动条样式。滑块平时宽 3 个逻辑像素，悬停和拖动时加宽到 5 个逻辑像素。两侧透明区域也能拖动，操作宽度保持 13 个逻辑像素。

| 输入 | 功能 |
| --- | --- |
| 微信、weixin、jianpan | 按应用名称、别名、拼音或首字母搜索，也包含 COSMIC 设置子页。稍后追加文件名搜索结果 |
| `a firefox` | 只看应用 |
| `f *.pdf ~/Documents` | 在指定目录下递归查找文件，默认从家目录开始。支持 `f "Project Brief" "Documents/Team Notes"`、`glob:` 和 `re:`。遵守 fd 默认隐藏文件和忽略规则，最多返回 12 项 |
| `=(18+6)*7` | 显示 168，回车复制。支持括号、四则、乘方和取余，也可直接输入算式 |
| `r cosmic-settings keyboard` | 回车或点击后直接启动程序，支持引号分组。命令模式不搜索文件，不自动解析管道和重定向 |

- 点击左侧图标或按 Tab 打开范围选择，使用 ↑ ↓ 和回车选择。输入临时前缀时会覆盖所选范围，删除前缀后恢复。
- ↑ ↓ 循环选择，回车或单击打开。Esc 退出范围菜单、清空输入或关闭空搜索框。点击面板外也会关闭。

## 实时磨砂

通过 Wayland 的 `ext-background-effect-v1` 请求与 Blur App Shell 共用的 COSMIC 模糊渲染。默认底板不透明度为 64%，边缘带细高光。文字和图标独立绘制，深色主题会加深底色，增强浅色背景上小字的对比度。在「应用背景模糊 → COSMIC 浮层 → Search Light」中单独调整底板不透明度、开关和磨砂强度。下次打开浮层时读取 `layer:cosmic-search-light`。独立强度需要安装带 `panel-blur.patch` 的合成器并重新登录，否则沿用系统主题。面板的 16 像素圆角区域随结果列表和显示尺寸变化更新，面板外保持透明，搜索框顶部固定，结果区在下方伸缩。程序不抓取屏幕。

缺少组件或合成器不支持模糊时，自动沿用 98.5% 不透明度的原样式。可执行 `COSMIC_SEARCH_LIGHT_BLUR=0 cosmic-search-light` 单次关闭效果进行对比，注意先关闭已有浮层。

## 安装与恢复

针对本机 Pop!_OS 26.04 的用户级 DAM 配置。构建依赖见[共享浮层](../cosmic-overlays/)。文件搜索使用 fd-find，拼音检索使用 icu-devtools 中的 uconv，复制计算结果使用 GTK 剪贴板。

```sh
../cosmic-overlays/build-local build --locked --release
./install.py install      # 首次安装
./install.py update       # 保留已有快捷键，仅更新程序和用户服务
./install.py verify       # 检查入口、DAM 和 COSMIC 绑定
./install.py restore      # 将 Alt+Space 恢复为系统 Launcher
/usr/bin/python3 -B -m unittest
```

安装器把程序放在 `~/.local/lib/cosmic-search-light`，入口为 `~/.local/bin/cosmic-search-light`。快捷键校验失败时使用内存中的原值恢复。只合并 DAM 个人清单和 COSMIC 自定义映射中的 Alt+Space。恢复时同样只改这一个组合，保留其他快捷键。安装器遇到第三方自定义操作会停止。安装与更新会立即启动后台服务，恢复会停用并删除该服务。


## 渲染验证

运行 `../cosmic-overlays/tests/render.sh` 检查当前界面。运行 `../blur-app-shell/tests/panels.sh` 可在带补丁的合成器上验证搜索与切换器的磨砂效果。
