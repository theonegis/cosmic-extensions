# COSMIC App Grid

使用 Rust + GTK 4 的独立 Wayland 应用网格，按 **Super+Space** 打开。用户服务 `cosmic-app-grid.service` 随图形会话启动，预先构建隐藏的网格并缓存图标。快捷键通过 D-Bus 唤醒面板。收起后清空搜索和选中状态，释放键盘焦点。监测已安装应用及图标主题的变化，下次展开时核对 COSMIC 配色。原版系统应用库保留。

## 布局与操作

- 打开时面板居中，搜索栏位置随后保持固定，筛选只改变下方结果区的高度。默认每行 10 列，每列 120 个逻辑像素，两侧各留 18 像素。窄屏缩小列宽。高度按行数变化，含顶部搜索栏在内最高为屏幕的 80%，超出后在图标区滚动。
- 纵向滚动条的滑块平时宽 3 个逻辑像素，鼠标悬停或拖动时加宽到 5 个逻辑像素。两侧的透明区域也可拖动，操作宽度保持 13 个逻辑像素。
- 长名称单行省略。鼠标移到图标或名称上时在原位置换行显示全名，移开后折叠。没有悬浮提示框、文件夹或底部工具栏。
- 打开后可直接输入中文、英文、拼音或首字母。点击图标或回车启动，方向键选择。有输入时左右键移动光标，Backspace 和 Delete 编辑文本。
- 单按 Esc、再次按 Super+Space 或点击面板外均直接关闭。面板不保存查询或启动记录。
- 使用 COSMIC 主题色、字体和图标。与 Search Light 共用磨砂样式，在 DAM 的「常驻功能 → 面板磨砂」单独设置开关和不透明度，默认 64%，深色主题加深底色。Wayland 的背景效果协议可用时只模糊圆角面板内的背景，不支持时使用近乎不透明的底板。

## 图标右键菜单

- **隐藏图标** 会立即移除当前图标并补齐网格，保留搜索词和滚动位置。启动器在用户应用目录写入同名 `.desktop`，设置 `Hidden=true` 和 `NoDisplay=true`。系统文件保持原样，其他遵循这两个字段的菜单和搜索工具也可能不再显示该应用。隐藏不会卸载应用或改写托盘固定列表。
- **固定到应用托盘** 会将应用追加到 COSMIC Dock 的收藏列表，立即显示勾选标记。再次点击可取消固定。每次打开菜单都会读取当前列表，保留原有顺序。写入失败时会显示提示。
- 恢复时，先在下方第一条命令的结果中找到对应文件名，再把示例文件名替换成实际名称。已有用户启动项会恢复原件。若隐藏文件后来被手动修改，恢复操作会停止以免覆盖改动。

```sh
grep -l '^# cosmic-app-grid hidden ' "${XDG_DATA_HOME:-$HOME/.local/share}"/applications/*.desktop
~/.local/bin/cosmic-app-grid --unhide example.desktop
```

## 本机安装和恢复

构建依赖和 Rust 界面测试见[共享浮层](../cosmic-overlays/)。安装器使用系统 Python 3 和本机 DAM。网格独立运行，可以单独升级。

```sh
./install.py install  # 首次安装，设置快捷键及个人顶栏入口
./install.py update   # 已安装时替代 install，保持当前快捷键和顶栏按钮
./install.py verify
./install.py restore
```

首次安装将程序安装到 `~/.local/lib/cosmic-app-grid/`，入口为 `~/.local/bin/cosmic-app-grid`。在 DAM 个人清单和 COSMIC 自定义映射中将 Super+Space 绑定到网格，禁用单按 Super 和 Super+/。若存在个人顶栏按钮 `local.Colloid.TopbarAppLibrary.desktop`，同步更新其启动命令。个人目录的 bin 应在会话 PATH 内。原版应用库和分组配置不变。

`restore` 将快捷键和个人顶栏按钮切回原版应用库，保留独立程序。安装器立即启动用户服务，顶栏按钮有变化时可重新加载按钮或重新登录。恢复会停用并删除常驻服务。单按 Super 和 Super+/ 保持禁用。Alt+Space 由 Search Light 安装器维护。

## 验证

运行 `../cosmic-overlays/tests/render.sh` 验证 Rust 面板和快捷键。运行 `/usr/bin/python3 -B -m unittest` 在临时目录测试安装、配置合并和恢复。配置写入前在内存保留原值，校验失败时撤销本次改动。

## 接管原版应用库和搜索器的入口

先安装或更新两个自定义面板。当前用户的 `~/.local/bin` 需要排在 `/usr/bin` 前面。所有模式都保留系统软件包和工作区服务。

| 命令 | 作用 |
| --- | --- |
| `./stock.py exclusive` | 跳过原版预加载，将顶栏和普通启动命令转给自定义应用网格与 Search Light。工作区的 `input`、`close` 调用转给对应面板，原版 Alt+Tab 命令转给已安装的 `dam-window-picker`。 |
| `./stock.py verify` | 核对两个用户入口的内容和执行权限。 |
| `./stock.py install` | 恢复旧的按需启动模式，保留跳过预加载的设置，允许主动调用原版程序。 |
| `./stock.py restore` | 移除受管理的两个入口。若要卸载自定义面板，先执行本项，再恢复各面板。 |

接管仅作用于当前用户通过 PATH 调用的命令。直接运行 `/usr/bin/cosmic-launcher` 或 `/usr/bin/cosmic-app-library` 仍然可用。未使用的原版专属命令（例如 `app-window-next`）在接管模式下不自动启动原版程序。当前桌面已有的快捷键和顶栏按钮文件保持原样。
