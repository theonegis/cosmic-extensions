# COSMIC App Grid

独立的 Wayland 应用网格，按 **Super+Space** 打开。用户服务 `cosmic-app-grid.service` 随图形会话启动，预先构建隐藏的网格并缓存图标。快捷键通过 D-Bus 唤醒面板。收起后清空搜索和选中状态，释放键盘焦点。监测已安装应用及图标主题的变化，下次展开时核对 COSMIC 配色。原版系统应用库保留。

## 布局与操作

- 面板居中，默认每行 10 列，每列 120 个逻辑像素，两侧各留 18 像素。窄屏缩小列宽。高度按行数变化，含顶部搜索栏在内最高为屏幕的 80%，超出后在图标区滚动。
- 长名称单行省略。鼠标移到图标或名称上时在原位置换行显示全名，移开后折叠。没有悬浮提示框、文件夹或底部工具栏。
- 打开后可直接输入中文、英文、拼音或首字母。点击图标或回车启动，方向键选择。有输入时左右键移动光标，Backspace 和 Delete 编辑文本。
- 单按 Esc、再次按 Super+Space 或点击面板外均直接关闭。面板不保存查询或启动记录。
- 使用 COSMIC 主题色、字体和图标。与 Search Light 共用磨砂样式，默认底板不透明度 64%，深色主题加深底色。Wayland 的背景效果协议可用时只模糊圆角面板内的背景，不支持时使用近乎不透明的底板。

## 本机安装和恢复

需要系统 Python 3、PyGObject、python3-gi-cairo、GTK 3、libgtk-layer-shell0 和本机 DAM。拼音转换使用 uconv。安装时复用相邻 [Search Light](../cosmic-search-light/) 的本地应用目录、主题读取和磨砂组件构建脚本，所需编译依赖见该项目。安装后的程序使用独立副本，不依赖 Search Light 进程和原版应用库的版本号。

```sh
./install.py install  # 首次安装，设置快捷键及个人顶栏入口
./install.py update   # 已安装时替代 install，保持当前快捷键和顶栏按钮
./install.py verify
./install.py restore
```

首次安装会在 `~/.local/state/cosmic-app-grid/` 备份将改动的文件，将程序安装到 `~/.local/lib/cosmic-app-grid/`，入口为 `~/.local/bin/cosmic-app-grid`。在 DAM 个人清单和 COSMIC 自定义映射中将 Super+Space 绑定到网格，禁用单按 Super 和 Super+/。若存在个人顶栏按钮 `local.Colloid.TopbarAppLibrary.desktop`，同步更新其启动命令。个人目录的 bin 应在会话 PATH 内。原版应用库和分组配置不变。

`restore` 将快捷键和个人顶栏按钮切回原版应用库，保留独立程序。安装器立即启动用户服务，顶栏按钮有变化时可重新加载按钮或重新登录。恢复会停用并删除常驻服务。单按 Super 和 Super+/ 保持禁用。Alt+Space 由 Search Light 安装器维护。

## 验证

`/usr/bin/python3 -B -m unittest` 检查布局、筛选、单行省略、模拟点击及临时目录内安装回退。界面测试需要显示连接。

`./render.sh` 使用本机 COSMIC、Xvfb、独立 HOME 与 D-Bus、libXtst、xwininfo 和 Pillow。按本机应用列表（含微信）及系统壁纸验证居中、实时磨砂、搜索、名称展开、按键和内外点击。另在进程常驻期间增删临时应用，验证两个面板的搜索结果随之更新。临时数据与截图存放于忽略的 build 目录。

## 接管原版应用库和搜索器的入口

先安装或更新两个自定义面板。当前用户的 `~/.local/bin` 需要排在 `/usr/bin` 前面。所有模式都保留系统软件包和工作区服务。

| 命令 | 作用 |
| --- | --- |
| `./stock.py exclusive` | 跳过原版预加载，将顶栏和普通启动命令转给自定义应用网格与 Search Light。工作区的 `input`、`close` 调用转给对应面板，原版 Alt+Tab 命令转给已安装的 `dam-window-picker`。 |
| `./stock.py verify` | 核对两个用户入口的内容和执行权限。 |
| `./stock.py install` | 恢复旧的按需启动模式，保留跳过预加载的设置，允许主动调用原版程序。 |
| `./stock.py restore` | 移除受管理的两个入口。若要卸载自定义面板，先执行本项，再恢复各面板。 |

接管仅作用于当前用户通过 PATH 调用的命令。直接运行 `/usr/bin/cosmic-launcher` 或 `/usr/bin/cosmic-app-library` 仍然可用。未使用的原版专属命令（例如 `app-window-next`）在接管模式下不自动启动原版程序。当前桌面已有的快捷键和顶栏按钮文件保持原样。
