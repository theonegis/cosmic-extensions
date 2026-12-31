# COSMIC Desktop Widgets

在 COSMIC 桌面上显示天气、月历、系统监控和设备状态。每个组件独立使用 Wayland Layer Shell 的 Bottom 层，位于普通窗口下方，不占用平铺区域。磨砂效果由 COSMIC 合成器提供，卡片采用系统主题的半透明背景和原生圆角。天气、RAM、播放音量和下载用青蓝色，月历、CPU、电池和上传用青绿色，麦克风用柔紫色。低电量和静音用红色提示。实际模糊程度取决于合成器和桌面背景。

安装 [DAM](../cosmic-dam/) 后，在「桌面组件」添加和移除卡片，在「常驻功能」管理小组件服务。工作区指示器可在「顶栏组件」管理。

## 运行

在 COSMIC 会话中进入本目录，运行以下命令。

```sh
cargo run --release --locked
```

需要 Rust stable、Cargo、libcosmic 编译依赖、系统 Python 3.9 以上和时区数据库。编译时会嵌入同仓库的 [cosmic-weather](../cosmic-weather/) 查询程序，请保留两个项目的相对路径。启动前在顶栏天气小程序中选择城市。没有选定城市时月历仍可使用。

- 按住任一卡片的非按钮区域拖动，松开左键保存位置。高屏默认上下排列，较矮的屏幕默认左右排列。当前使用第一个报告逻辑尺寸的显示器，拖动限于该屏幕。
- 天气按城市当地日期显示「12月30日 星期三」。卡片保留当前温度、天气状况、最高及最低温、体感、湿度、风速，以及从明天起五天的预报。缺失的预报以短横线表示。
- 点击右上角按钮刷新天气。请求期间箭头旋转，重复点击不会发起新请求。成功后箭头复原，失败时显示红色警告图标，点击即可重试。状态变化只占用按钮区域，已有预报保持可见。
- 月历从周一开始，按系统日期标记今天。点击左右箭头切换月份，点击「今天」返回本月。
- 终端前台运行时按 Ctrl+C 退出。若需要安装到应用库，运行 `make install` 构建并安装 Release 版。默认安装在 ~/.local，需将 ~/.local/bin 加入登录环境的 PATH。运行 `make uninstall` 移除程序及应用入口，配置保留。

## 系统监控

CPU 和 RAM 共用一个 264 × 220 的小号组件。芯片图标表示全部逻辑处理器的平均忙碌率，内存条图标表示已用内存占比。每两秒读取本机 /proc/stat 和 /proc/meminfo，以相邻样本计算 CPU 占用（空闲时间含 iowait），内存按 1 − MemAvailable / MemTotal 计算。首次采样或数据缺失时显示短横线。移除组件后停止采样。

右键表盘 → 外形，可选花瓣、四叶草、方糖或圆盘。选择保存在 shape.json。表盘沿用天气和月历的系统主题、透明度及描边，按轮廓设置原生背景模糊和鼠标响应区域。拖动任一表盘可移动整组。

## 设备状态

小号卡片上方三个圆环显示电池、默认输出和默认输入。电池每 10 秒更新，区分充电、已接电和电池供电。音量来自 PipeWire 的 PulseAudio 兼容服务或 PulseAudio，需要 `pactl` 支持 JSON。组件订阅设备、静音与音量变化，只读取状态，不打开录音流。根据当前默认设备的活动端口、总线及设备描述区分扬声器、有线耳机、蓝牙耳机、内置麦克风、外接麦克风和耳麦。蓝牙耳机仅用作输出时，输入仍显示实际选中的麦克风。无法识别时使用通用图标。

下方每秒统计所有已连接实体网卡的收发字节差，显示实时下载、上传速率和最近 24 次采样趋势。单位按 1000 进位。排除回环和虚拟接口，避免重复统计代理隧道。首个样本、断网或设备不可用时显示短横线。移除卡片后停止采样与音频订阅。

系统监控和设备状态保留各自的采样周期。采样值未变化时跳过重复通知，表盘和图表分层缓存，只有对应数据、外观或尺寸变化时才重绘相应图层。

## 顶栏工作区指示器

这是一项独立的顶栏小程序。每个可见工作区对应一个标记，当前工作区显示为长条。点击圆点直接切换，工作区数量、顺序及选中状态随合成器更新。多屏按当前顶栏所在输出筛选。点击目标前会复核工作区仍然存在。

默认用户目录安装后执行 `make panel`，会备份当前顶栏并将指示器插入左侧前两个图标之后。只保留上次变更前的列表，保存在 `~/.local/state/cosmic-desktop-widgets/panel-previous/`。运行 `cosmic-workspace-dots --check` 只读核对当前序号和总数。卸载前用 `make remove-panel` 单独移除指示器，保留其他顶栏项目。

## 尺寸与自动对齐

右键卡片，展开「尺寸」选择档位。各组件在 src/kind.rs 声明支持的尺寸。多档组件才显示尺寸菜单。天气与月历支持全部四档，系统监控和设备状态只支持小号。所有组件共用 6∶5 的外框比例。尺寸按逻辑像素计算，保存到 sizes.json。

| 档位 | 宽 × 高 |
| --- | --- |
| 超大 | 528 × 440 |
| 大 | 456 × 380 |
| 中（默认） | 396 × 330 |
| 小 | 264 × 220 |

拖动时，距另一张卡片的边缘或中心线 12 个逻辑像素以内会自动对齐。并排或上下摆放时，靠近间距为 16 的位置会吸附。继续拖出吸附范围即可自由移动。相邻且对齐的卡片在切换尺寸时会自动调整间距。

## 数据与布局

每 30 秒检查顶栏选中的城市和日期。桌面版通过 [Open-Meteo](https://open-meteo.com/) 按城市坐标请求含今天的六天预报。正常情况下每 90 分钟刷新，失败时保留缓存，15 分钟后重试。首次启动时可暂用顶栏缓存。不会修改顶栏的城市列表，也不请求设备定位。

配置目录遵循 XDG_CONFIG_HOME，默认位于 ~/.config。读取 cosmic-weather/cities.json 的首个城市，在 cosmic-desktop-widgets/ 中分别保存 layout.json 和 weather.json。退出后移走 layout.json 即可恢复默认位置。

## 校验

```sh
make test
cargo clippy --locked --all-targets -- -D warnings
```

测试覆盖位置限制、拖动偏移、布局序列化、月历日期和天气查询逻辑。桌面入口校验需安装 desktop-file-utils。

## 右键管理和登录自启

在桌面空白处右键，选择「添加桌面小组件」→「天气」「月历」「系统监控」或「设备状态」（英文界面为 Add Desktop Widget → Weather / Calendar / System Monitor / Device Status）。在卡片上右键选择「删除小组件」。每种卡片保留一个实例，重新添加会恢复位置并将其移到桌面图标上方。删除只改变 visible.json 中的显示状态，不会清除城市或布局。全部删除后进程仍监听添加请求。

桌面菜单由本仓库 [Quick Look 补丁](../quicklook/desktop.patch) 中的 cosmic-files-applet 提供，检测到 ~/.local/bin/cosmic-desktop-widgets 后显示。原版 COSMIC Files 不含此菜单。也可以运行 `cosmic-desktop-widgets --add weather` 或 `cosmic-desktop-widgets --remove calendar`，两种操作都接受 weather、calendar、monitor 和 status。使用 `cosmic-desktop-widgets --add status` 可单独添加设备状态卡片。

安装至默认用户目录后，`make autostart` 启用并启动由 cosmic-session.target 管理的用户服务。用 `systemctl --user status cosmic-desktop-widgets` 查看状态。更新程序后可使用 `systemctl --user restart cosmic-desktop-widgets`。卸载前先用 `make disable-autostart` 停用服务。
