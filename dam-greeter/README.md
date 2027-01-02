# DAM Greeter

独立 Rust + libcosmic 全屏登录前端，沿用 Pop!_OS 的 `cosmic-greeter.service`、系统 `cosmic-comp`、[greetd IPC](https://docs.rs/greetd_ipc/) 及既有 PAM 配置。无需 gtkgreet、额外桌面或合成器补丁。同一个程序包含独立的会话锁屏模式，复用日期、时钟、头像、输入框外观、壁纸和主题。默认保留系统锁屏，用户可以按下文单独启用会话入口。

- 上方显示本地日期和时间，中间为账号头像、默认用户名和认证输入框。按回车或点击箭头提交，左下角可切换用户名。账号默认取安装时运行 sudo 的桌面用户。不会自动填入密码。
- 启动和提交新用户名时，从 `/var/lib/AccountsService/icons/<用户名>` 读取系统头像，以原图短边为直径居中裁成最大内切圆。登录和锁屏共用透明抗锯齿边缘，不叠加外圈，不改动原图。仅支持不超过 2 MiB 的 PNG 或 JPEG 普通文件，不跟随符号链接，也不访问用户家目录。切换账号时清空上一个头像。没有可用图片时显示山景，登录流程保持不变。
- 右下角列出系统 `/usr/share/wayland-sessions` 下可用的 Wayland 桌面入口，COSMIC 排在首位。只支持简单命令和参数，不执行用户填写的启动命令。未适配 X11 会话、特殊启动参数及多屏同步登录。
- `prepare.py` 以普通用户读取 COSMIC 当前明暗模式的统一壁纸，导出一份去除元数据的模糊 JPEG。登录时只读这份静态图片，输入框使用高对比度半透明背景。更换壁纸后重新生成并安装，系统登录界面不会实时访问家目录。
- 登录前端与系统原版分开安装。旧的 US 标签程序和维护任务在迁移时按安装记录校验、清理。标准字体和光标维护继续独立运行。DAM 性能维护及登录前检查会验证程序能启动、能枚举 COSMIC 会话。管理员安装的程序需手动更新。检查失败时启动脚本尝试调用发行版登录器。

## 右上角状态和关机菜单

登录和锁屏共享右上角磨砂状态栏。依次显示固定的 US 英文标识、网络、电池和关机图标。前三项只读。网络和电池通过 NetworkManager 和 UPower 的状态变更消息更新，不扫描网络、不切换连接，也不需要额外常驻服务。无电池时显示插头。

仅密码字段限定为可打印 ASCII，包括英文字母、数字、空格和英文标点。遇到其他字符时会提示，需修正后再提交。使用非 ASCII 密码的账号不要启用此版本。当前桌面键盘布局为 US，程序不改全局布局或 Fcitx 设置。

只有关机图标可点击。锁屏的控件隐藏时可移动鼠标唤出。点击关机图标会清空当前输入，菜单固定显示挂起、重启和关机。打开时在后台查询 [logind 的权限及设备支持情况](https://man7.org/linux/man-pages/man5/org.freedesktop.login1.5.html)，未确认、无权限或不支持的选项置灰且不可点击，只有返回 `yes` 才启用。执行前再次检查。不会提升权限、跳过抑制器或更改系统策略。

挂起直接请求系统执行。重启和关机需要在屏幕中央再次确认，点取消或对话框外部可退出。任何能接触此设备的人均能请求锁屏时系统允许的电源操作，重启或关机会导致未保存的工作丢失。电源菜单不会解锁或进入桌面。图形回归只向私有模拟服务发送电源请求。

## 登录时隐藏控制台诊断

当登录器连接到虚拟终端时，启动脚本在合成器启动前把标准输出和错误输出送入 systemd 日志。可用 `journalctl -b -t dam-greeter-vt` 查看本次启动，使用 `-b -1` 查看上次启动。已重定向到文件或管道的测试输出继续保留。不会清空控制台、修改内核参数或隐藏系统恢复提示。原版登录器的故障回退入口仍在。

已经安装本前端且使用仓库原有启动脚本时，单独更新脚本即可。下一次进入登录界面时生效。

```bash
python3 -B tests/quiet.py
sudo /usr/bin/install -o root -g root -m 755 "$PWD/start" /usr/local/lib/dam-greeter/start
```

## 重启和关机时的控制台交接

在终端里执行 `sudo reboot` 或 `sudo poweroff` 时，系统的关机广播可能写到图形会话下方的虚拟终端，在 Plymouth 动画前后短暂露出。可用 `sudo reboot --no-wall` 或 `sudo poweroff --no-wall` 做单次对照，这也会取消本次给其他终端的广播。

启用会话锁屏后，DAM 复用登录管理器的 `PrepareForShutdown(true)` 通知，只在本地 Wayland 会话的控制终端、前台进程组、活动虚拟终端和图形模式都匹配时清除该终端的当前文字页。通过 [logind 的关机延迟接口](https://systemd.io/INHIBITOR_LOCKS/) 让清屏先于会话退出，尝试后立即释放，不设固定等待时间。系统拒绝时仍尝试响应通知。保留终端滚动历史和系统日志，不切换终端，不修改 Plymouth 或内核设置。无法确认时跳过。桌面先退出或之后才出现的内核、固件和恢复提示不受控制。隔离测试不触发物理关机。

升级只替换磁盘文件。要用 `sudo reboot` 检查新版本，请先注销并重新登录 COSMIC。使用 `journalctl -b -1 --grep="DAM shutdown VT handoff"` 可核对上次交接结果。`cleared` 表示已写入清屏指令，`skipped` 表示前台或终端条件不匹配，`unavailable` 表示无法打开或写入终端。这些状态不记录屏幕内容，也无法判定动画结束后是否又有文字写入。

## 跟随桌面配色

登录界面使用安装时指定的默认账号上次同步的 COSMIC 配色。DAM 的「COSMIC 主题」任务监听明暗模式、强调色和背景色。桌面用户运行 `dam-greeter --sync-theme`，将模式和两组 RGB 共 7 字节写入安装目录中的 `palette`。该文件归默认用户所有，由登录器账号所在组读取。目录和程序仍由管理员管理。登录器不读取用户家目录，也不接受外部 CSS。切换用户名时保持同一套配色，锁屏不受影响。

密码框使用半透明底色，用户切换和桌面选择沿用状态栏的磨砂效果。登录箭头、选区和确认按钮根据强调色的相对亮度选用黑色或白色前景。配色文件无效时使用内置浅色配色。壁纸的模糊程度独立于配色。更换桌面主题后留出数秒等待同步，下一次启动登录界面时生效。关闭 DAM 的主题维护后，可用桌面账号手动执行 `/usr/local/lib/dam-greeter/dam-greeter --sync-theme`。

## 构建和隔离验证

需要 Rust 2024、libcosmic 的 Wayland 构建依赖、GLib、Linux-PAM、ImageMagick 和 Python 3.11 或以上版本。图形测试使用发行版 cosmic-comp、Xvfb、xauth、xwininfo、libXtst、dbus-run-session、PyGObject 和 Pillow。使用普通桌面账号在本目录执行。

```bash
python3 -B prepare.py                  # 可选，生成本机预览壁纸
./build.sh --test
build/dam-greeter --check              # 枚举系统会话
build/dam-greeter --check-avatar "$USER"
build/dam-greeter --check-locker       # 只读检查，原版正在运行时预期返回 3
```

两个图形测试均使用临时家目录、独立 Xvfb、私有 D-Bus 和嵌套合成器。登录测试使用模拟 greetd 套接字，检查明暗配色、无配色回退、错误重试、切换账号及会话交接。锁屏测试程序单独编译，使用示例账号、模拟认证和模拟 logind，验证错误输入、锁屏互斥、休眠唤醒、重复锁定和客户端异常退出时的解锁请求计数。PAM 单元测试只使用临时服务目录。预览保存在 `build/greeter-light.png`、`build/greeter-dark.png` 和 `build/locker.png`。不要安装测试程序。

## 从现有 DAM 登录界面升级或回退

如果登录和锁屏均已启用，并且用户入口未变，完成新版构建和隔离测试后，请用桌面用户执行以下命令。它会检查原入口，按需调用下方的管理员升级命令，核对安装结果并同步用户目录中的校验记录。不会重启服务或自动锁屏。若仅启用了登录界面，仍使用下方的 `install.py --upgrade`。

```bash
bash lock-entry.sh --upgrade
```

确认测试及预览后，`--upgrade` 只更新已启用的登录程序。它用登录器账号预检候选版本，并在同目录保留一份升级前程序 `dam-greeter.previous`。重复升级不会覆盖这份回退文件。保留启动脚本、默认用户、壁纸、配色和 greetd 配置。可从文字终端回退，两个操作均不重启服务。

```bash
sudo /usr/bin/python3 -I -B "$PWD/install.py" --upgrade
# 需要恢复升级前的程序时
sudo /usr/bin/python3 -I -B "$PWD/install.py" --rollback
```

## 安装与恢复

确认预览正常且可从文字终端登录后再执行。命令只更新此登录前端、旧标签维护项以及 `/etc/greetd/cosmic-greeter.toml` 的默认登录命令，保留认证服务、账号及终端号。不会重启登录服务，保存工作后重启生效。

```bash
sudo /usr/bin/python3 -I -B "$PWD/install.py" --apply
```

如需恢复原版，从可用桌面或 Ctrl+Alt+F3 文字终端登录，在本目录执行以下命令。安装器只替换已识别的命令，并保留其余设置。

```bash
sudo /usr/bin/python3 -I -B "$PWD/install.py" --restore
```

恢复后重启。若没有仓库，在 `/etc/greetd/cosmic-greeter.toml` 的 `[default_session]` 段把 `command` 改回 `"cosmic-greeter-start"`。

## 会话锁屏

[本机版本的 cosmic-session](https://github.com/pop-os/cosmic-session/blob/c59ef03/src/main.rs#L349-L350) 按名称启动 `cosmic-greeter`。本项目提供可选的 Rust 入口，依赖用户会话的 PATH 将 `~/.local/bin` 排在 `/usr/bin` 前面。COSMIC 尚未提供独立选择锁屏器的设置，升级后需重新核对查找顺序、会话重启策略及隔离测试。

仅当无参数、父进程是系统 cosmic-session、具备本地 Wayland 会话环境且无 greetd 套接字时，用户入口才尝试执行 `/usr/local/lib/dam-greeter/dam-greeter --session`。其他常规调用转交系统原版。登录服务使用独立的绝对路径。安装不改变 PAM、快捷键或自启动项。不要另行启动第二个客户端。

### 验证及启用

在本目录用桌面用户执行。要求系统原版仍在、登录前端已升级到相同的 Release 版本，且能通过 Ctrl+Alt+F3 登录文字终端。入口测试额外需要 Bubblewrap 和独立 PID、网络命名空间。

```bash
./build.sh --test
bash tests/entry.sh
bash lock-entry.sh --enable
bash lock-entry.sh --status
```

入口测试在临时家目录安装和撤销，使用发行版 cosmic-session、cosmic-comp、原版锁屏及本项目 Release 程序，模拟 logind 挂起和唤醒，终止隔离的 DAM 进程并检查原版接管。密码输入和解锁另用模拟账号测试。不会挂起主机或向系统 PAM 提交密码。

启用只新增 `~/.local/bin/cosmic-greeter`，保留原版，校验记录位于 `~/.local/state/dam-lock-entry/`。拒绝覆盖已有文件。重新登录后用 `ps -C dam-greeter,cosmic-greeter -o pid,ppid,args` 检查，预期当前用户只有 `dam-greeter --session`。先保存工作并在设备旁验证 Super+L 和密码解锁，再测试真实挂起唤醒。请勿在验证前依赖新锁屏无人值守。

### 回退

每个 logind 会话只尝试启动 DAM 一次。正常运行没有额外守护进程。若客户端退出且 COSMIC 再次启动它，入口会在本次会话改用原版，即使崩溃时桌面未锁也会请求锁定。一次性恢复任务最多运行 12 秒，检查原版休眠抑制器后通过 logind 重新请求锁屏，不发解锁请求。原版没有提供就绪确认，若会话管理器、合成器或 logind 本身出错，无法保证恢复。

要永久恢复原版，或回退到不带锁屏模式的旧登录程序之前，先在桌面或文字终端执行以下命令。回退只删除与记录匹配的用户入口，下次登录生效，不会解锁当前会话。

```bash
bash lock-entry.sh --rollback
```

若黑屏，先在文字终端用 `loginctl list-sessions` 确认图形会话编号，可用 `loginctl lock-session 编号` 再次请求锁屏。若仍无法恢复，撤销用户入口后重启，未保存的工作可能丢失。

### 锁屏行为

会话模式不显示切换用户和桌面会话选择按钮。按 Esc 或闲置 15 秒清空输入并隐藏解锁区。程序监听 logind 锁屏和休眠信号，使用 [Wayland 会话锁](https://wayland.app/protocols/ext-session-lock-v1) 为每个输出创建独立表面。当前锁定的 iced 版本在请求与确认时各通知一次，升级时要重新核对顺序。

锁屏通过当前用户及 `cosmic-greeter` PAM 服务进行认证、账号状态和最终用户名检查，不接受外部解锁信号。仅支持单次隐藏密码提示。登录则通过 greetd 支持多轮提示。图片只加载本地 JPEG 和 PNG，最大 2 MiB 且长宽各不超过 4096 像素。真实冷启动、密码认证、物理多屏热插拔、实际休眠和真实硬件上的异常恢复仍需实机验证。

锁屏表面获得键盘焦点后，用 Wayland 的键盘快捷键抑制协议避免桌面组合键截走密码字符。即使继承了 Super 状态，也只接受键盘布局生成的可打印文本，不把 Ctrl 组合键当作密码。失焦或验证成功时释放抑制。若快速再次锁屏后看到“请点按此处输入密码”，点按密码区即可请求焦点。

COSMIC 整屏放大由合成器处理。如需关闭 Super 加触控板滚动或鼠标滚轮放大，在 COSMIC 辅助功能中关闭鼠标缩放快捷键（用户配置 `com.system76.CosmicComp/v1/accessibility_zoom` 的 `enable_mouse_zoom_shortcuts` 设为 `false`，恢复时改回 `true`）。这是全桌面偏好，安装器不改写。桌面键盘缩放和显示比例独立，进入锁屏前已经启用的放大镜可能仍然有效。

### 弹出菜单

登录会话列表、电源菜单和关机、重启确认框共用圆角磨砂面板。程序将本地壁纸缩小，首次打开面板时模糊并按面板位置裁切，单独叠加浅色或深色底和文字。不截取屏幕，也不读取桌面窗口。壁纸不可用时使用主题纯色底。右上角电源菜单和右下角会话菜单共用行高、最小宽度、内边距、圆角和悬停样式。名称居中，当前会话左侧显示勾选标记，较长的会话名可以撑宽面板。确认操作保留主题强调色。回归测试覆盖浅深色、默认配色、按下状态的文字对比度和模拟电源操作。

浅色面板以 TopBar 和 Dock 为视觉参考，保留经模糊的壁纸色彩和静态细颗粒。菜单与壁纸同属一个表面，由程序内部绘制，不读取桌面画面。截图测试检查亮度下限和文字对比度。
