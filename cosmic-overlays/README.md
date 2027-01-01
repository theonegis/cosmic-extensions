# COSMIC 浮层

[应用网格](../cosmic-app-grid/)与 [Search Light](../cosmic-search-light/) 共用 Rust + GTK 4 界面。两个用户服务分别运行 `cosmic-overlays grid` 和 `cosmic-overlays light`，各自维护应用目录、键盘焦点和 D-Bus 入口。网格按完整应用列表确定初始位置，Search Light 按屏幕高度定位。筛选时搜索栏保持原位，结果区和圆角磨砂范围向下展开或收起。`src/frost.c` 负责 GTK 4 窗口与 Wayland 背景效果协议之间的衔接。

## 构建与更新

从仓库根目录操作。需要支持 Rust 2024 的工具链、C 编译器、pkg-config、GTK 4.12 以上开发文件、gtk4-layer-shell、Wayland 开发文件、wayland-scanner 及提供 ext-background-effect-v1 的 wayland-protocols。桌面上需要运行支持 layer-shell 的 Wayland 合成器。拼音使用 uconv，文件搜索使用 fdfind 或 fd。安装脚本使用系统 Python 3 和当前用户的 DAM。

在本机 Pop!_OS 上，如果已安装 GTK 4 运行库但缺少 GTK 开发文件，可先运行 `./cosmic-overlays/prepare-deps`。脚本将开发包解压到本项目的 build 目录，不写系统目录。安装器会将本地提取的 gtk4-layer-shell 运行库放在可执行文件旁边。

```sh
./cosmic-overlays/build-local build --locked --release
./cosmic-app-grid/install.py update
./cosmic-search-light/install.py update
./cosmic-app-grid/install.py verify
./cosmic-search-light/install.py verify
```

已有安装用 `update` 保留快捷键、顶栏按钮、常用应用统计和磨砂参数。初次安装请使用各项目的 `install`。两个入口独立更新，共用安装检查、服务配置和快捷键回退逻辑。恢复系统入口的步骤见[应用网格说明](../cosmic-app-grid/README.md#接管原版应用库和搜索器的入口)。

## 验证

```sh
./cosmic-overlays/build-local test --locked --release
./cosmic-overlays/tests/render.sh
BENCH=1 N=10 ./cosmic-overlays/tests/render.sh
```

界面测试面向本机 COSMIC 环境，需要 Xvfb、xauth、xwininfo、libXtst、dbus-run-session、Pillow 和测试壁纸所用的 GTK 3 Python 绑定。在独立 HOME、D-Bus 和 1280×800 虚拟屏幕中验证快捷键、搜索栏位置、磨砂范围、关闭、应用变更和常用应用计分。测试失败时在 cosmic-app-grid/build 保留截图和日志，成功后自动清理。设置 `KEEP_TEST_OUTPUT=1` 可保留成功时的输出。性能测试用软件渲染，记录按下空格到提交首个带磨砂区域的画面所需时间，单列首次打开，后续取中位数。该时间不包含显示器刷新。

## 独立桌面图标

`cosmic-overlays desktop` 使用 GTK 4 与 Wayland 底层表面，不注册文件管理器。它沿用 COSMIC Files 的桌面开关、图标大小与间距，监听桌面目录、挂载和配置事件。关闭所有项目后不显示窗口。列表从右上向下排列，跳过点文件和 `.hidden` 中列出的项目。双击或按回车使用 GIO 的默认应用，空格或 F2 编辑文件名，默认只选中扩展名前的部分。挂载和回收站不支持改名。

目前只在单个输出上显示。桌面空白右键菜单、图标拖放和多屏行为尚未对齐，因此先并行提供独立入口，保留原来的自动启动和开关。请勿在已有图标可见时同时运行两种实现。构建使用 `./build-local build --release --locked`，用 `./build-local test --release --locked` 验证。仅在测试桌面运行 `./build-local run --release --locked -- desktop` 试用。
