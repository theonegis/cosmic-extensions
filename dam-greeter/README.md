# DAM Greeter

独立 Rust + GTK 4 全屏登录前端，沿用 Pop!_OS 的 `cosmic-greeter.service`、系统 `cosmic-comp`、[greetd IPC](https://docs.rs/greetd_ipc/) 及既有 PAM 配置。无需 gtkgreet、额外桌面或合成器补丁。锁屏仍由系统负责。

- 上方显示本地日期和时间，中间为账号头像、默认用户名和认证输入框。按回车或点击箭头提交，左下角可切换用户名。账号默认取安装时运行 sudo 的桌面用户。不会自动填入密码。
- 启动和提交新用户名时，从 `/var/lib/AccountsService/icons/<用户名>` 读取系统头像，居中裁为圆形。仅支持不超过 2 MiB 的 PNG 或 JPEG 普通文件，不跟随符号链接，也不访问用户家目录。切换账号时清空上一个头像。没有可用图片时显示山景，登录流程保持不变。
- 右下角列出系统 `/usr/share/wayland-sessions` 下可用的 Wayland 桌面入口，COSMIC 排在首位。只支持简单命令和参数，不执行用户填写的启动命令。未适配 X11 会话、特殊启动参数及多屏同步登录。
- `prepare.py` 以普通用户读取 COSMIC 当前明暗模式的统一壁纸，导出一份去除元数据的模糊 JPEG。登录时只读这份静态图片，输入框使用高对比度半透明背景。更换壁纸后重新生成并安装，系统登录界面不会实时访问家目录。
- 登录前端与系统原版分开安装。旧的 US 标签程序和维护任务在迁移时按安装记录校验、清理。标准字体和光标维护继续独立运行。DAM 性能维护及登录前检查会验证程序能启动、能枚举 COSMIC 会话。管理员安装的程序需手动更新。检查失败时启动脚本尝试调用发行版登录器。

## 登录时隐藏控制台诊断

当登录器连接到虚拟终端时，启动脚本在合成器启动前把标准输出和错误输出送入 systemd 日志。可用 `journalctl -b -t dam-greeter-vt` 查看本次启动，使用 `-b -1` 查看上次启动。已重定向到文件或管道的测试输出继续保留。不会清空控制台、修改内核参数或隐藏系统恢复提示。原版登录器的故障回退入口仍在。

已经安装本前端且使用仓库原有启动脚本时，单独更新脚本即可。下一次进入登录界面时生效。

```bash
python3 -B tests/quiet.py
sudo /usr/bin/install -o root -g root -m 755 "$PWD/start" /usr/local/lib/dam-greeter/start
```

## 跟随桌面配色

登录界面使用安装时指定的默认账号上次同步的 COSMIC 配色。DAM 的「COSMIC 主题」任务监听明暗模式、强调色和背景色。桌面用户运行 `dam-greeter --sync-theme`，将模式和两组 RGB 共 7 字节写入安装目录中的 `palette`。该文件归默认用户所有，由登录器账号所在组读取。目录和程序仍由管理员管理。登录器不读取用户家目录，也不接受外部 CSS。切换用户名时保持同一套配色，锁屏不受影响。

密码框、用户切换和桌面选择使用半透明底色。登录箭头、选区和菜单选中项根据强调色的相对亮度选用黑色或白色前景。配色文件无效时使用 GTK 主题。壁纸的模糊程度独立于配色。更换桌面主题后留出数秒等待同步，下一次启动登录界面时生效。关闭 DAM 的主题维护后，可用桌面账号手动执行 `/usr/local/lib/dam-greeter/dam-greeter --sync-theme`。

已经启用本前端时，在本目录更新 Release 程序和配色即可。此操作不运行 `prepare.py`，不覆盖已安装的壁纸、默认用户、启动脚本或 greetd 配置。自动同步需同时更新 [DAM 后端](../cosmic-dam/)。

```bash
./build.sh
sudo /usr/bin/python3 -I -B "$PWD/install.py" --update-theme
```

## 构建和验证

需要 GTK 4.12 或更新版本的开发文件、Rust 2024 工具链、ImageMagick 和 Python 3.11 或更新版本。以下命令在本目录执行。用户名、壁纸和截图留在本机。

```bash
./build.sh
build/dam-greeter --check-avatar "$USER"  # 可选，仅检查头像解码，不启动登录流程
python3 -B prepare.py                   # 也可传入一张本地壁纸的路径
python3 -I -B install.py                # 不写系统
cargo test --locked --release
python3 -B -m unittest discover -s tests
for theme in light dark fallback; do TEST_THEME=$theme bash tests/mock.sh; done
```

安装后可运行 `/usr/local/lib/dam-greeter/dam-greeter --check-avatar` 检查默认账号。返回值 1 表示将使用山景，不影响登录。

图形测试使用 Xvfb、xwininfo、XTest、Pillow、独立 D-Bus 会话和嵌套系统合成器。测试使用虚构账号及临时 Unix 套接字，模拟认证失败、重试、切换账号和交接。不会调用真实 PAM。测试会检查明暗模式切换、配色记录和按钮实际像素。最后一次运行的预览保存在 `build/greeter.png`。真实冷启动、认证和指纹等仍需实际登录验证。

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

## 会话锁屏主题预览

[锁屏主题](lock/) 把中文日期和大号时钟放在上方，圆形头像、账号和半透明输入栏居中靠下。仅在嵌套 COSMIC 会话用发行版 GTKLock 4 渲染，使用示例账号标识，不显示键盘布局按钮。预览保存在 `build/lock-preview.png`，不提交图片、账号或壁纸。

**此主题仅用于隔离测试。** [COSMIC 原生锁屏](https://github.com/pop-os/cosmic-greeter/blob/master/src/locker.rs) 直接绘制当前键盘布局，未提供独立隐藏开关。它还要响应 logind 的锁定和挂起信号。一个客户端持有锁时，本机合成器拒绝另一客户端的锁定请求。此外，[GTKLock 4 的认证流程](https://github.com/jovanlanik/gtklock/blob/v4.0.0/src/auth.c) 未执行原锁屏的 PAM 账号状态检查。因此不把它绑定到 Super+L，不接管锁屏服务，也不改变登录器或 PAM 配置。

使用系统仓库的 GTKLock 4 和 libgtk-session-lock0，可仅解压到测试目录。另需上文图形测试依赖及 zh_CN.UTF-8 语言环境。可选用 `prepare.py` 生成的磨砂壁纸，文件缺失时改用纯色背景。在本目录运行以下命令。

```bash
mkdir -p build/lock-debs
(
  cd build/lock-debs
  apt-get download gtklock libgtk-session-lock0
  for pkg in gtklock_*.deb libgtk-session-lock0_*.deb; do dpkg-deb -x "$pkg" samples; done
)
bash tests/lock.sh
```

测试新建独立 Xvfb 显示器、D-Bus 和 Wayland 套接字，检查锁定确认、时钟和解锁控件的可见性，再确认第二个客户端收到结束事件。测试不输入密码，不验证真实账号解锁。无需也不应将测试脚本设为锁屏命令。
