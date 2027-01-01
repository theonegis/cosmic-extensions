# COSMIC Tabler Icons

为本机 Pop!_OS 26.04 的 COSMIC 顶栏提供 Noctalia 风格的单色图标。使用 [Tabler Icons 3.63.0](https://github.com/tabler/tabler-icons) 的 outline SVG，按 24 单位画布、1.9 描边适配 XS 面板。图标版权和 MIT 许可见 [assets/LICENSE](assets/LICENSE)。小程序代码及本地修改遵循 GPL-3.0-only。

[COSMIC Shell Kit](../cosmic-shell-kit/) 内嵌网络、电池、通知中心、应用库和工作区按钮图标。平铺、音量及播放控件、蓝牙和电源菜单运行系统小程序，只为这些进程加载专用图标目录。天气继续用相邻的 cosmic-weather 工程单独构建。Status Hub、输入法图标和 Dock 不受影响。

## 安装与恢复

在已配置 DAM、Colloid-Tabler 和原面板入口的机器上运行。先准备好 cosmic-weather 的 Cargo 依赖，天气构建使用冻结模式。

```sh
./build.sh
python3 -B test-install.py
python3 -B -m unittest test_weather
./install.py
python3 -B ../cosmic-shell-kit/install.py --panel-only --enable-panel
```

安装器通过原 ID 定位顶栏的十个条目，只替换已存在的对应 ID。已使用 local.Tabler.Topbar 入口时，升级只需按 [Shell Kit 安装说明](../cosmic-shell-kit/#部署到已配置的桌面) 操作，不需要重写面板列表。下一次启动时生效。用 `./install.py --remove` 恢复原入口，变更前的面板列表保存在 `~/.local/state/cosmic-tabler-icons/panel-previous/`。

## 自动维护与测试

DAM 的 `clients` 任务检查 Shell Kit 与顶栏天气的运行库，缺库时尝试从相应工程重建 Release 程序。没有独立的 tabler 构建任务。禁用 Shell Kit 时入口直接调用系统小程序。

`python3 -B generate.py --applets-only` 生成图标供 `python3 -B check.py` 检验。Shell Kit 构建脚本将同一套图标生成到 Cargo 的输出目录，不写入系统图标主题。
