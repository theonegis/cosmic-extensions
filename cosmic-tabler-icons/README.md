# COSMIC Tabler Icons

为本机 Pop!_OS 26.04 的 COSMIC 顶栏提供 Noctalia 风格的单色图标。使用 [Tabler Icons 3.63.0](https://github.com/tabler/tabler-icons) 的 outline SVG，按 24 单位画布、1.9 描边适配 XS 面板。图标版权和 MIT 许可见 [assets/LICENSE](assets/LICENSE)。小程序代码及本地修改遵循 GPL-3.0-only。

## 安装与恢复

本机已安装。顶栏图标和天气程序均使用 Release 构建。首次构建或修改项目后，在已配置 cosmic-local-build 用户服务模板的本机执行以下命令。

```sh
./build.sh
python3 test-install.py
python3 -m unittest test_maintenance test_weather
./install.py
```

使用 `./install.py --remove` 恢复原入口。安装器保留组件顺序和未涉及的条目，在 `~/.local/state/cosmic-tabler-icons/panel-previous/` 按文件只保留上次变更前的顶栏列表。首次切换会重新加载相关小程序。安装器同时启用自动检查。使用 --no-systemd 只部署文件，适用于测试环境。

## 作用范围

- 仅改 `com.system76.CosmicPanel.Panel/v1` 的 plugins_wings、plugins_center。11 个独立的 local.Tabler.Topbar 入口保留原小程序的通知、悬停、缩放等元数据。安装程序不修改系统二进制、Dock、全局图标主题或原 desktop 文件。
- 工作区、应用库、平铺、音量及播放控件、蓝牙、网络、电池、通知、电源使用同版 cosmic-applets 的专用构建。保留原小程序消息与状态逻辑，只在顶栏视图使用内嵌 SVG。Wi-Fi 继承本机四档透明度，电池保留 9 档电量、充电闪电和限充下划线。未知图标回退原主题。
- 天气基于相邻 cosmic-weather 源码以 Release 模式构建，独立使用 `build/weather/target`，避免复用同名原版程序。只有顶栏使用新图标，弹窗保留原图标。Status Hub 的入口保留 Tabler 线框。可选的托盘适配使用应用网格中的图标，保留输入法状态和时钟。

## Status Hub 应用图标

先安装 [Colloid-Tabler](https://github.com/theonegis/linux-config-tweak/tree/main/colloid-tabler-icons)、Status Hub Flatpak 和本目录的顶栏组件。需要 Rust、Cargo、Git、patch、dpkg-dev、Flatpak、Python 3、GTK 4 / GdkPixbuf 的 PyGObject 绑定和 Pillow。然后执行以下命令。

```sh
python3 -B -m unittest test_status_hub
./install.py --status-hub-only
```

这一步只注册 Status Hub 维护规则并运行一次 DAM 的 `tabler` 任务。保留顶栏和 Dock 布局、托盘顺序、固定项及原有任务开关。已暂停的任务可用 `dam enable tabler` 恢复自动检查。只部署文件时先运行 `./status-hub/build`，再运行 `./install.py --status-hub-only --no-systemd`，此时不会操作用户服务。

- 托盘原本优先采用应用提交的图像或路径，透明留白不一。现在按桌面文件 ID、窗口类、图标名和应用名建立索引，保留 Unite 的别名。以 128 像素画布居中，图形长边占 112 像素，保留原始比例。使用应用网格原图，监视器的单独配色不会影响托盘。
- 只替换主图。Fcitx 5、WowType、Rime 和 IBus 继续显示实时状态。独立角标和菜单仍由上游处理。应用把未读状态直接画进主图时，该变化会被固定图标替代。无法匹配时保留原托盘图标。
- DAM 复用 `tabler` 的构建锁、低优先级调度和定时器。用户级、系统级 Flatpak 的 `.changed` 事件会触发检查，其他应用更新只刷新有变化的应用图标。Status Hub 部署、运行时、清单或补丁变化，以及程序校验失败，才需要重建。无需常驻新进程。
- 根据已安装 Flatpak 的 `files/manifest.json` 定位官方仓库的唯一主源码提交。新版本需要能访问 GitHub 和 Cargo 依赖。严格应用[补丁](status-hub/primary.patch)，按锁文件编译 Release，运行图标测试并确认输入法保护测试通过，在实际 Flatpak 环境中检查动态库。发布前再次核对部署。构建缓存位于 `~/.cache/cosmic-tabler-icons`。
- 仅为受管顶栏实例只读挂载 `~/.local/lib/cosmic-tabler-icons/status-hub`。启动时核验版本和程序摘要。来源不明、补丁冲突、构建或验证失败时使用 Flatpak 原版，下次触发重试。切换产物只重载该实例。若上游结构不再兼容，需要适配补丁后再安装。

## 自动维护

`cosmic-local-build@tabler` 复用现有用户级 path、timer 和 service 模板。专用的 service.d 覆盖文件只替换 Tabler 实例的构建命令。dpkg 状态变更会触发检查，登录后和每六小时补查。在 DAM 的「源码补丁」页可查看“Tabler 顶栏图标”。

```sh
dam tasks
dam patches
dam run tabler
dam logs tabler
dam disable tabler
dam enable tabler
```

维护时读取已配置的 cosmic-applets 二进制版本及其源包版本。版本、构建输入及输出校验一致时不重复编译。升级后从 APT 取对应源码，在临时目录保留本机的通知字体修补并应用顶栏改动，编译前测试 SVG，编译后检查动态链接和程序加载。发布前复查软件包与输入，原子替换二进制后写入 ready.json。自动维护使用安装目录下的脚本和 SVG 副本，工作区修改需要重新部署。

启动器仅接受匹配版本与文件状态的产品。源码缺失、补丁冲突、编译或验证失败时，受管按钮和七个系统小程序直接执行 /usr/bin 下的原版。服务结束时仅向需要切换的受管顶栏进程发送 TERM，由 COSMIC 面板重新拉起。仅过期的组件会短暂重载，不重启面板、Dock 或桌面。失败时保留任务日志，由下次触发重试。独立的天气与 Status Hub 不随 cosmic-applets 更新。

依赖 APT 源码索引、用户 Rust stable、dpkg-dev、libudev 和 D-Bus 开发文件、桌面维护中的 desktop-repair/customize.py、librsvg、GdkPixbuf 及 Pillow。缺少 libudev 开发文件时会尝试在临时目录解包。手工构建天气还需相邻 cosmic-weather 项目和已缓存的天气依赖。

## 测试

`python3 -m unittest test_weather` 在临时目录中模拟 Cargo 调用，检查即使设置了共享的 `CARGO_TARGET_DIR`，天气仍使用独立的 Release 目录。测试还会运行打包脚本，验证 Debug 和 Release 同时存在时只打包 Release，缺少 Release 时直接报错。整个测试无需编译或安装小程序。

`python3 check.py` 对 98 个状态做 SVG 渲染检查，检查信号强度递增以及电池、音量、通知等分档，输出 build/states.png。测试图使用浅深两种前景色。实际颜色由面板主题提供。测试安装脚本在临时 HOME 中重复安装并卸载，验证还原与 Dock 隔离。

### 电池状态和通知历史

电池图标分别读取 UPower 的外接供电和电池状态。仅当系统使用外接供电、显示电池的 State 为 Charging 时才显示闪电。暂停、已满、放电和未知状态使用普通电量图标。即使电量百分比不变，状态改变也会刷新。此逻辑不修改固件阈值或提示音。源码中的旧判断消失后，交给上游处理，不再改动其订阅。

维护器把 `battery.py` 纳入版本校验，构建时校验 UPower 依赖的源文件。可选的 `keep-panel.json` 支持通过 `reload` 指定仅重载一个小程序，旧文件仍默认重载网络图标。保留范围限定在指定的上一代程序和新的构建摘要之间。通知历史使用 DAM 提供的逐项字体检查，若构建生成了检测报告，会把结果带入 `ready.json`。
