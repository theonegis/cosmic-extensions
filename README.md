# 个人自用的 COSMIC 桌面扩展

**项目约定**　所有后续改动禁止修改系统、应用和第三方依赖的上游源码。通过原生配置、公开接口和独立扩展实现定制，可以开发、编译和更新自研组件。详见[桌面定制原则](AGENTS.md#桌面定制原则)。

这些扩展用于 Pop!_OS 26.04 上的 COSMIC 桌面。点击项目名称可查看依赖、安装步骤和回退方法。

本仓库统一维护 COSMIC 专用的配置、快捷键、手势、应用、组件和扩展。跨桌面通用的 Linux 和应用配置由 [linux-config-tweak](https://github.com/theonegis/linux-config-tweak) 维护。详见[仓库分工](AGENTS.md#仓库分工)。

搜索「DAM」或运行 `dam gui` 打开[桌面外观管理器](cosmic-dam/)。同仓库提供 [DAM 配置与命令行](cosmic-dam/backend/) 和 [Kvantum 启动修复](cosmic-kvantum/)。

[DAM Greeter](dam-greeter/) 是可选的独立 Rust + libcosmic 登录前端。沿用 greetd 和系统认证，保留磨砂壁纸，跟随默认用户的明暗模式、强调色和背景色，显示时间和系统账户头像，切换用户时同步更新头像，右下角选择 Wayland 桌面。默认保留系统锁屏。

[DAM Locker](dam-greeter/#会话锁屏) 已合入同一程序。可在隔离验证后单独启用当前用户的 COSMIC 会话入口。沿用 `Super+L` 和系统休眠信号，异常重启时本次会话恢复原版锁屏。

DAM 通过 input-remapper 将 `Super+C`、`Super+V` 分别映射为 `Ctrl+Shift+C`、`Ctrl+Shift+V`，具体操作取决于当前应用。

`Super+F` 切换当前窗口全屏。DAM 把进入全屏的窗口送到同屏独立工作区，应用自行全屏也适用。退出后优先返回仍可用的原工作区，并恢复进入全屏前的最大化状态。

Super+E 调用官方 Bennu 文件管理器。DAM 不再构建 Bennu，桌面图标独立运行。

在 **DAM → 快捷键** 按组自定义窗口位置、跨屏操作和截图。Super+方向键贴边或调整平铺排列。Super+Shift+方向键沿用原版 Move 动作。Super+S 打开交互截图，Super+Ctrl+S 截取当前屏幕，Super+Alt+S 截取当前窗口。配合方向键，Super+Ctrl 移动光标，Super+Alt 移动窗口，Ctrl+Alt 同时移动两者。Super+0 到 Super+9 切换第 1 到第 10 个已有工作区。

## 开发与安装约定

优先使用原生配置、公开协议和可独立升级的插件或扩展。当前配置和扩展状态见 [DAM 维护清单](cosmic-dam/backend/#软件包更新与扩展状态)。运行时代码优先 Rust 或 C++，独立界面沿用 GTK 4，COSMIC 面板使用 libcosmic。复用现有进程和构建流程，部署 Release。常规更新不保留旧版本，明确有风险时才临时备份。详见[开发约定](AGENTS.md)。

自研顶栏组件采用[统一的弹窗布局](cosmic-shell-kit/#顶栏弹窗布局)。设置名称靠左，开关和操作靠右，分段选项等宽，列表只在滚动时显示细滚动条。系统原版面板组件沿用各自的主题行为。

## 项目一览

| 项目 | 功能 |
| --- | --- |
| [DAM 桌面外观管理器](cosmic-dam/) | 用一个入口管理按需工具、常驻功能、自动维护、桌面组件、顶栏组件、应用适配和快捷键。采用 Rust 和 GTK 4，按页读取，关闭后不常驻。 |
| [Blur App Shell](blur-app-shell/) | 为 Wayland 应用设置背景磨砂，自动跳过可识别的启动闪屏，独立处理 Warp 最大化和全屏四角。分别调整应用网格、Search Light 和 Switcher 的磨砂开关及底板不透明度。 |
| [COSMIC 视觉测试](cosmic-auto-build/) | 在隔离桌面比较搜索、切换器和桌面重命名效果。 |
| [COSMIC App Grid](cosmic-app-grid/) | 按 `Super + Space` 或点击顶栏「应用程序」唤醒常驻的磨砂网格。每行 10 个应用，按行调整高度，最高占屏幕 80%。顶部可直接搜索，长名称悬停时原位展开。右键可立即隐藏图标，或勾选「固定到应用托盘」将应用加入 Dock。 |
| [COSMIC Search Light](cosmic-search-light/) | 按 `Alt + Space` 唤醒常驻搜索面板。根据近期搜索频率动态推荐应用，默认最多显示 7 个，单击即可启动，按 Tab 可调整数量。支持搜索应用、设置和文件，计算或运行命令。单按 Super 和 Super+/ 已禁用。 |
| [监视器和系统设置图标](cosmic-dam/backend/#系统监视器的应用图标) | 配合 Colloid-Tabler，监视器应用列表用彩色图标，面板和程序坞的小部件设置用单色线框。只在监视器启动时读取应用元数据。 |
| [COSMIC Icon Fix](cosmic-icon-fix/) | 修复工作区预览、应用切换与窗口切换中的通用齿轮图标。工作区总览保留 12 像素圆角，修复大窗口预览只显示磨砂背景的问题。兼容 Unite App Icons，由 DAM 维护。 |
| [COSMIC Switcher](cosmic-switcher/) | 用 `Super + Tab` 按应用切换，或用 `Alt + Tab` 跨显示器和工作区查看窗口。实时预览在固定底板内等比居中。可选[最大化贴边磨砂](cosmic-switcher/#最大化贴边磨砂)，保留顶部贴边和 Dock 铺满布局。支持 DAM 服务管理。 |
| [COSMIC Window State](cosmic-window-state/) | 复用切换器记忆最大化状态。贴边尺寸由系统与应用协商。 |
| [COSMIC Shell Kit](cosmic-shell-kit/) | 独立网络、电池、按内容自适应高度的通知横幅、通知中心、应用库与工作区按钮。音频、蓝牙、电源、平铺复用系统小程序和专用 Tabler 图标目录。DAM 检查客户端依赖。 |
| [COSMIC Tabler Icons](cosmic-tabler-icons/) | 仅在顶栏使用 Tabler 线性图标，动态显示信号、电量、充电、天气和通知状态。 |
| [COSMIC Status Hub](cosmic-status-hub/) | 自研 Rust 顶栏托盘，每行最多 5 个图标。右键入口即可固定、隐藏或排列应用。使用统一尺寸的应用图标，直接读取输入法状态显示中、A、US，无需替换 Fcitx 托盘模块。DAM 自动刷新图标、检查依赖并按需重建。 |
| [COSMIC Weather](cosmic-weather/) | 在顶栏显示天气，支持多城市收藏、中文和拼音搜索、未来 5 小时及最多 5 天的预报。 |
| [COSMIC Privacy](cosmic-privacy/) | 位于顶栏中央天气组件之后。检测到录音、摄像头、画面捕获或键鼠控制时显示图标，可查看应用和最近活动，管理已有的 Portal 授权。 |
| [COSMIC App Control](cosmic-app-control/) | 点击顶栏最左侧的监视器图标，查看各工作区的应用、窗口数和进程。选中卡死的应用后可确认强制退出或重启。 |
| [COSMIC Desktop Widgets](cosmic-desktop-widgets/) | 桌面卡片提供灵动岛、天气、月历、CPU 与内存和设备状态，支持拖动对齐和布局记忆。独立的顶栏工作区指示器支持点击切换。 |
| [COSMIC Panel Frost](cosmic-panel-frost/) | 原版面板与独立 Rust 扩展配合，将磨砂延迟到弹窗有内容的首帧。DAM 随桌面组件自动维护。 |
| [Quicklook](quicklook/) | 独立 Peek 文件预览工具，保留桌面文件默认打开与重命名回归测试。 |
| [Unite App Icons](unite-app-icons/) | 配合 Colloid 统一应用图标的视觉尺寸，图标或托管启动项更新后自动刷新 Dock 应用列表。 |

## 近期更新

### 独立 Wayland 磨砂

[独立磨砂](blur-app-shell/) 通过客户端协议请求背景模糊和不透明度，保留原有规则。DAM 不再构建合成器，迁移后重新登录使用系统原版 `/usr/bin/cosmic-comp`。四指切换工作区沿用系统动画，8 像素微移和分屏尺寸重试停用。

### 顶栏隐私指示器

[隐私活动](cosmic-privacy/)空闲时隐藏，使用 Colloid-Tabler 单色图标。通过 PipeWire、摄像头和 Portal 监测，支持停止部分采集流、查看最近 20 条记录和管理授权。绕过这些接口的截图和模拟输入可能无法识别。

### Rust + GTK 4 界面

[面板磨砂设置](blur-app-shell/README.md#只升级设置窗口)、应用网格和 Search Light 使用 Rust + GTK 4。两个常驻面板共用[浮层代码和构建流程](cosmic-overlays/)。输入或清空搜索内容时，搜索栏固定在初始位置，只有下方结果区改变高度。

### Launcher 和 Search Light 常驻加速

[App Grid（Launcher）](cosmic-app-grid/) 和 [Search Light](cosmic-search-light/) 随图形会话在后台启动。按快捷键时通过 D-Bus 显示已准备好的面板，省去重复加载 GTK 和扫描应用的时间。网格缓存应用图标，安装或卸载应用后两个面板都会刷新列表。收起面板会释放键盘焦点、清空输入并停止尚未完成的文件搜索。

已安装两个自定义面板时，可在仓库根目录执行以下命令。首次安装请按两个项目的说明使用 `install`。

```sh
./cosmic-app-grid/install.py update
./cosmic-search-light/install.py update
./cosmic-app-grid/stock.py exclusive
./cosmic-app-grid/stock.py verify
```

`update` 保留已有快捷键和顶栏按钮配置。`exclusive` 跳过原版应用库和搜索器的登录预加载，将顶栏按钮和工作区输入转给对应的自定义面板。接管仅对当前用户生效，需要 `~/.local/bin` 在 `/usr/bin` 之前。系统软件包和工作区服务均保留。要恢复原版命令入口，运行 `./cosmic-app-grid/stock.py restore`。详见[接管与回退说明](cosmic-app-grid/README.md#接管原版应用库和搜索器的入口)。

### 窗口状态与外观

- **普通窗口外观** 默认由应用和系统处理。在 DAM 的「应用与面板磨砂」中可为选中的应用单独开启磨砂和调整不透明度，未选中的应用保持原样。
- **最大化记忆** 由常驻切换器复用 Wayland 窗口事件。普通窗口的位置与尺寸交给系统和应用。
- **首次开启磨砂** 后完全退出应用，再从应用列表启动。不透明度作用于整个窗口，强度跟随系统主题。XWayland 应用（包括当前的 WPS）保留原设置。

### 顶栏状态、天气和中文输入

- **[工作区指示器](cosmic-desktop-widgets/README.md#顶栏工作区指示器)** 用圆点表示可见工作区，长条标记当前工作区。点击圆点即可切换，工作区增删时自动更新。按默认路径安装桌面组件后，在 `cosmic-desktop-widgets/` 运行 `make panel`，指示器会插入顶栏左侧前两个图标之后。用 `make remove-panel` 可单独移除。
- **电池图标** 根据 UPower 分别判断外接供电和实际充电状态。只有接通外部电源且正在充电时才显示闪电。充满或暂停充电后，即使电量百分比没变，图标也会更新。
- **[独立工作区预览与桌面图标](cosmic-shell-kit/)** 继续使用原来的快捷键、顶栏按钮和四指上滑。总览仅在工作区和窗口卡片内使用半透明磨砂背景，卡片间完全透明，标题和预览保持清晰，支持实时工作区缩略图、拖动重排、按设置键入搜索和 12px 窗口圆角。桌面图标支持多屏、右键添加组件、默认应用、重命名与拖放复制。两个入口在 DAM 的「常驻功能」管理，由 `clients` 检查依赖。

- **Dock 右键菜单** 使用 DAM 的 [主题圆角配置](cosmic-dam/backend/policy/corner_radii)。菜单项半径为 12，外框半径为 13，匹配 1 个逻辑像素的内缩。共享中号圆角的控件也会生效。
- **网络与通知** 由 [Shell Kit](cosmic-shell-kit/) 提供。网络组件合并连续的无线扫描事件，保留 Wi-Fi、VPN 和飞行模式控制。横幅与通知中心共用同一 Rust 程序，通过面板连接同步历史、操作和清除状态，保留分组和勿扰设置。DAM 随客户端检查用户级通知入口，无需重编系统通知服务。
- **[触控板手势](cosmic-dam/backend/maintenance/scripts/cosmic-local-build/)** 由系统 libinput 识别手势。快慢三指滑动统一逐帧拖动，抬手后 240 毫秒内再次识别到三指滑动可续拖。水平布局下四指左右切换工作区，上滑打开总览，下滑最小化焦点窗口。DAM 只编译自研手势模块。
- **小程序弹窗** 使用[面板磨砂扩展](cosmic-panel-frost/)，保留原版顶栏、Dock 和主题，避免先闪出空白磨砂。可在 DAM 常驻功能中停用。
- **天气** 支持多城市收藏。顶栏弹窗与桌面卡片统一显示所选城市当天的月日和星期，逐小时预报保留当地时刻。「管理城市」优先在面板内输入，原版面板缺少文字输入协议时按需打开独立窗口。两种方式均使用系统输入法，共用城市列表。中国大陆城市优先使用 UApi，失败时回退到 Open-Meteo，其他地区默认使用 Open-Meteo。

### 桌面小组件配色与设备状态

[灵动岛](cosmic-desktop-widgets/#灵动岛) 默认显示日期和时间，播放音乐或视频时自动切换到带封面的 Mini 播放器。展开可查看播放进度和剩余时间，支持跳转时可拖动进度条。鼠标移入展开磨砂面板，移出后自动收起。可在设备与代理流量、媒体播放、剪贴板、应用资源排行之间切换，按住时钟拖动可调整位置。剪贴板记录首次需手动开启，重启和重新登录后记住开关，文本、图片和文件引用等历史仅保存在内存中。可在 DAM 的「桌面组件」或桌面右键菜单管理。

桌面小组件、自研顶栏弹窗和通知横幅共用[磨砂样式](cosmic-shell-kit/src/glass.rs)，随系统明暗模式和强调色调整。背景对比不足时自动提高底色不透明度，高对比度主题使用实色。通知横幅只模糊圆角内的背景，文字和操作按钮保持清晰。原版小程序沿用系统主题。

[桌面小组件](cosmic-desktop-widgets/)用颜色区分不同指标。天气、内存、播放音量和下载使用青蓝色，月历、CPU、电池和上传使用青绿色，麦克风使用柔紫色。红色用于低电量和静音提醒。天气卡片按所选城市的当地时间显示日期，例如「12月30日 星期三」，并保留未来五天的预报。

天气卡片右上角的刷新箭头在请求期间旋转，成功后复原。失败时保留已有预报，点击红色警告图标即可重试。

在桌面空白处右键选择「添加桌面小组件 → 设备状态」，或运行 `cosmic-desktop-widgets --add status`。这张 [264 × 220 的卡片](cosmic-desktop-widgets/README.md#设备状态) 显示电量、充电状态和默认输入、输出音量。图标随实际使用的扬声器、耳机或麦克风切换。音频状态读取需要支持 JSON 的 `pactl`。

卡片每秒更新下载和上传速率，并显示最近 24 秒的趋势。只统计已连接的实体网卡，避免代理隧道重复计数。

### 文件打开、预览与桌面操作

独立桌面图标按文件类型交给系统默认应用处理，文件管理器沿用 Bennu 或用户选择的程序。COSMIC Files 使用发行版原版。

| 操作位置 | 快捷键与行为 |
| --- | --- |
| 桌面文件或文件夹 | 按 `空格` 或 `F2` 重命名，按 `Enter` 打开。重命名框自动选中扩展名前的名称，尺寸不再受文件选择器的历史记录影响。 |
| 桌面空白处 | 安装 [桌面组件](cosmic-desktop-widgets/) 和 [独立图标层](cosmic-overlays/#独立桌面图标) 后，右键选择「添加桌面小组件」。 |

桌面图标从每台显示器的右上角向下排列，满一列再向左。文件名使用透明背景和文字阴影，悬停和选中时保留系统高亮。详见 [独立桌面图标说明](cosmic-overlays/#独立桌面图标)。

### 快速切换、实时预览与图标

- **快按和长按使用同一界面。** `Super + Tab` 按应用分组显示大图标，`Alt + Tab` 按窗口显示实时缩略图，每页最多 8 个。快速松键后立即请求切换，浮层从首次绘制起至少显示约 210 毫秒。等待缩略图时最长约 360 毫秒，松键后不拦截后续输入。
- 只捕获当前可见窗口条目的画面，捕获失败时显示应用图标，关闭切换器后释放预览。[COSMIC Icon Fix](cosmic-icon-fix/) 让工作区预览与切换器共用图标解析逻辑，按应用 ID、`StartupWMClass` 和图标名匹配微信等应用。
- [Unite App Icons](unite-app-icons/) 更新图标或托管启动项后，在主题缓存写入成功时刷新一次 Dock 应用列表。预检或扫描未发现变化时跳过刷新。
- 在支持 `ALT_HOLD` 的 Desktop Appearance Manager（DAM）和 input-remapper 配置下，按住左 Alt 时，焦点变化不会再让预览提前关闭。松开左 Alt 确认窗口选择，松开 Super 确认应用选择，两者互不干扰。
- 在任一模式下，加按 Shift 可反向切换，按 Esc 可取消。切换器不占用 `Ctrl + Tab`。

### 搜索与切换浮层的磨砂效果

在 DAM 打开「常驻功能 → 应用与面板磨砂」按应用设置开关、不透明度和窗口别名，也可单独调整三个面板。应用网格和 Search Light 默认不透明度为 64%，Switcher 为 88%。强度由系统主题决定。重新打开面板即可生效。


## 安装与升级

- **窗口最大化记忆** 随 [Switcher](cosmic-switcher/) 安装。[Blur App Shell](blur-app-shell/) 使用原版合成器提供的 Wayland 协议。
- **天气小程序需要手动添加到顶栏。** 安装后打开「COSMIC 设置 → 桌面 → 面板 → 配置面板小程序」，添加「天气」。更新后重新加载天气小程序和桌面入口即可使用独立中文输入窗口。

### 自动维护与回退

DAM 复用软件包变动通知和定时检查，覆盖 WPS 选项主题与光标、已安装的桌面组件依赖。WPS 候选窗通过独立 Fcitx 5 插件实现，支持 XWayland 缩放和鼠标选词，在「自动维护」中检查，无需修改输入法源码。自动扫描在 Unite 完成后检查 Colloid-Tabler 子主题。见[维护触发与故障处理](cosmic-dam/backend/#应用和组件维护)。

[桌面外观管理器（DAM）](cosmic-dam/backend/) 通过 `dam tasks` 管理应用网格、Search Light 和 Switcher 的常驻服务。[Switcher](cosmic-switcher/) 可在未安装旧版切换器的环境中直接安装和回退。[Tabler](cosmic-tabler-icons/) 为 Shell Kit 提供图标。网络与电池随 `clients` 维护，无需构建 cosmic-applets。Switcher、Tabler 和桌面小组件的安装入口使用 Release 构建。

系统合成器、面板和文件管理器直接使用原版。顶栏、磨砂、桌面图标等功能由独立扩展提供。DAM 的「按需工具 → 扩展状态」可查看已安装的组件，WPS 维护位于「自动维护」。

| 需要做什么 | DAM 命令 |
| --- | --- |
| 核对系统入口与扩展安装状态 | `dam patches` |
| 同步应用磨砂，检查桌面与面板扩展 | `dam hub blur sync`、`dam run clients` |
| [检查界面变化](cosmic-auto-build/README.md#视觉回归) | 首次用 `dam visual --baseline` 建立基准，之后运行 `dam visual`。测试在隔离桌面上对比搜索和切换浮层、重命名框等画面，差异图保存在本机。 |

维护器不会关闭当前会话。需要排查问题时，可按[原版核心程序诊断说明](cosmic-auto-build/README.md#原版核心程序诊断)临时切回系统版本，保留桌面配置。
