# COSMIC 浮层

[应用网格](../cosmic-app-grid/)与 [Search Light](../cosmic-search-light/) 共用 Rust + GTK 4 界面。两个用户服务分别运行 `cosmic-overlays grid` 和 `cosmic-overlays light`，各自维护应用目录、键盘焦点和 D-Bus 入口。网格按完整应用列表确定初始位置，Search Light 按屏幕高度定位。筛选时搜索栏保持原位，结果区和圆角磨砂范围向下展开或收起。`src/frost.c` 负责 GTK 4 窗口与 Wayland 背景效果协议之间的衔接。

应用网格和 Search Light 每次显示时读取 COSMIC 当前的明暗模式、面板底色、文字色与强调色。桌面图标的悬停和焦点背景随强调色自动更新。支持六位 RGB 和八位 RGBA，读取失败时使用 GTK 主题色。磨砂强度仍由用户规则控制。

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

`cosmic-overlays desktop` 在每台显示器的可用区域创建一个底层窗口，沿用 COSMIC Files 的同一桌面目录、图标大小、间距和三个显示开关。右上角开始向下排列，满列后向左，跳过点文件和 `.hidden` 列出的项目。监听目录、挂载、设置、显示器热插拔及分辨率变化，无需轮询。不注册文件管理器，不改写文件关联，不同时启动原来的 `cosmic-files-applet`。

- 关闭全部图标时，桌面空白处仍可右键新建文件或文件夹、粘贴、打开终端、更换壁纸、调整显示及桌面外观、排序、设置桌面显示选项。安装 [桌面组件](../cosmic-desktop-widgets) 后，菜单可添加天气、日历、CPU 和内存、设备状态和灵动岛。仅点击「应用」才保存视图选项。遇到未知字段或并发编辑时保留原有设置。
- 使用 COSMIC 的 `zcosmic_overlap_notify_v1` 获取各输出上桌面组件所占的区域，在点击范围中动态扣除这些矩形。组件可响应鼠标，空白处仍然可以右键。没有该协议的合成器仍能显示图标，建议先启动图标层再启动桌面组件。
- 双击或回车按当前 MIME 默认应用打开文件，关联缺失或启动失败时可选择应用。可直接启动设置了执行权限的桌面启动项及程序。空格、F2 进入改名，默认选中扩展名之前的文字。Home 可添加前缀，Enter 确认，Esc 取消。
- 文件右键支持打开方式、剪切、复制、复制路径、属性和移至回收站。支持拖出文件、拖入桌面或文件夹以及文件夹递归复制。拖放只复制，桌面内显式剪切后粘贴才移动。重名时停止，不自动覆盖。组件矩形内的点击优先交给组件。排序按会话保存，暂不提供自由摆放、多选框选、压缩解压和清空回收站。

### 隔离测试

使用 `./build-local test --release --locked` 和 `./build-local build --release --locked`。另需 [桌面组件](../cosmic-desktop-widgets) 的 Release 构建、Xvfb、libXtst、xwininfo、Pillow、私有 D-Bus 和能运行嵌套窗口的 cosmic-comp。

- `tests/desktop.sh` 在临时目录启动独立 COSMIC，检查桌面菜单、真实日历点击、组件添加请求、桌面配置、重命名、默认应用、文件拖放、可执行桌面启动项和回收站显隐。
- `tests/outputs.sh` 使用 Sway 的 headless 后端创建两个不同尺寸的虚拟输出，验证拔除和重新连接。可以使用系统 Sway，也可以将所需二进制包解压至 `build/multiscreen`。不连接当前桌面。
- 成功后默认清理测试会话。调试时可设置 `KEEP_TEST_OUTPUT=1` 保留隔离日志和截图。
