# COSMIC App Grid

独立的 Wayland 应用网格，按 **Super+Space** 或点击顶栏「应用程序」打开。使用个人目录中的程序和快捷键，不覆盖系统应用库。收起后进程退出，下次打开时重新读取当前可见的桌面应用、图标和 COSMIC 主题。

## 布局与操作

- 面板居中，默认每行 10 列，每列 120 个逻辑像素，两侧各留 18 像素。窄屏缩小列宽。高度按行数变化，含顶部搜索栏在内最高为屏幕的 80%，超出后在图标区滚动。
- 长名称单行省略。鼠标移到图标或名称上时在原位置换行显示全名，移开后折叠。没有悬浮提示框、文件夹或底部工具栏。
- 打开后可直接输入中文、英文、拼音或首字母。点击图标或回车启动，方向键选择。有输入时左右键移动光标，Backspace 和 Delete 编辑文本。
- 单按 Esc、再次按 Super+Space 或点击面板外均直接关闭。面板不保存查询或启动记录。
- 使用 COSMIC 主题色、字体和图标。与 Search Light 共用磨砂样式，默认底板不透明度 64%，深色主题加深底色。Wayland 的背景效果协议可用时只模糊圆角面板内的背景，不支持时使用近乎不透明的底板。

## 本机安装和恢复

需要系统 Python 3、PyGObject、python3-gi-cairo、GTK 3、libgtk-layer-shell0 和本机 DAM。拼音转换使用 uconv。安装时复用相邻 [Search Light](../cosmic-search-light/) 的本地应用目录、主题读取和磨砂组件构建脚本，所需编译依赖见该项目。安装后的程序使用独立副本，不依赖 Search Light 进程和原版应用库的版本号。

```sh
./install.py install
./install.py verify
./install.py restore
```

安装会在 `~/.local/state/cosmic-app-grid/` 备份将改动的文件，将程序安装到 `~/.local/lib/cosmic-app-grid/`，入口为 `~/.local/bin/cosmic-app-grid`。在 DAM 个人清单和 COSMIC 自定义映射中将 Super+Space 绑定到网格，禁用单按 Super 和 Super+/。若存在个人顶栏按钮 `local.Colloid.TopbarAppLibrary.desktop`，同步更新其启动命令。个人目录的 bin 应在会话 PATH 内。原版应用库和分组配置不变。

`restore` 将快捷键和个人顶栏按钮切回原版应用库，保留独立程序。安装或恢复后重新加载该按钮或重新登录。单按 Super 和 Super+/ 保持禁用。Alt+Space 由 Search Light 安装器维护。

## 验证

`/usr/bin/python3 -B -m unittest` 检查布局、筛选、单行省略、模拟点击及临时目录内安装回退。界面测试需要显示连接。

`./render.sh` 使用本机 COSMIC、Xvfb、独立 HOME 与 D-Bus、ImageMagick、libXtst、xwininfo 和 Pillow。按本机应用列表（含微信）及系统壁纸验证居中、实时磨砂、搜索、名称展开、按键和内外点击。临时数据与截图存放于忽略的 build 目录。

## 原版应用库和搜索器按需启动

安装两个独立程序后可选用 `./stock.py install`，用 `./stock.py verify` 检查，或用 `./stock.py restore` 撤销。重新登录后生效。要求 COSMIC 会话的 PATH 中 `~/.local/bin` 排在 `/usr/bin` 之前，系统提供 busctl、flock 和 gdbus。

两个同名用户脚本只跳过 cosmic-session 无参数预加载，且会检查独立程序和个人快捷键仍然存在。工作区预览输入、原版快捷键等主动调用仍可启动系统程序。第一次调用后，原版程序可能常驻至注销。工作区服务不受影响。恢复操作只移除内容完全匹配的脚本，保留系统软件包和所有快捷键。
