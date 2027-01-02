# DAM Locker

使用 Rust、libcosmic 和 Wayland 会话锁协议绘制锁屏。中文日期和大号时间居中靠上，下方显示圆形头像、账号和半透明密码栏。界面隐藏键盘布局标识，沿用当前布局。按 Esc 或闲置 15 秒会清空输入并隐藏解锁控件。

**目前只供隔离测试。** 本机的 [cosmic-session](https://github.com/pop-os/cosmic-session/blob/master/src/main.rs#L326-L327) 直接启动 `cosmic-greeter`，尚未找到能让独立客户端独占锁屏的官方配置。项目没有安装或自启步骤。保留原版锁屏、登录界面、PAM 配置和 `Super+L`，无需重启或回退。不要把实验入口 `--session` 设为快捷键或自启动命令。

## 构建和检查

需要支持 Rust 2024 的工具链、libcosmic 的 Wayland 构建依赖及 Linux-PAM。使用普通桌面用户在本目录执行。

```sh
./build.sh
build/dam-locker --check
```

构建使用 Cargo.lock 和 Release 优化。检查只读取 PAM 配置文件是否存在、当前本地 Wayland 会话的账号和会话 ID，并查找同一用户的锁屏进程。检测到 `cosmic-greeter` 或另一个 `dam-locker` 时退出码为 3，无法确认前置条件时为 1。退出码 0 也不代表允许接管。进程检查无法保证独占。

## 隔离回归

运行 `./build.sh --test`。需要发行版 cosmic-comp、Xvfb、xauth、xwininfo、libXtst、dbus-run-session、Python 3、PyGObject、Pillow 和支持 `pam_start_confdir` 的 Linux-PAM。

- 单元测试用临时 PAM 目录验证认证和账号检查各自失败时均拒绝解锁，并验证密码提示规则。
- 图形测试创建临时用户目录、私有 D-Bus、Xvfb 和嵌套 COSMIC。独立测试程序使用示例账号及模拟认证。测试包括错误输入、正常解锁、模拟休眠与唤醒、重复锁定和客户端异常退出时的协议请求计数。预览在 `build/locker.png`，不提交截图。
- 真实桌面密码、实际挂起、物理多屏热插拔、客户端崩溃后的系统恢复和连续快速重锁仍需独立验证。测试仅检查客户端没有发送多余的解锁请求，不能证明合成器的崩溃恢复策略。

## 接口与限制

实验入口订阅 logind 的锁屏和休眠事件。每个输出使用独立的 [Wayland 锁屏表面](https://wayland.app/protocols/ext-session-lock-v1)。锁定后才上报锁定状态并释放休眠延迟。当前锁定的 iced 依赖在发送请求和收到确认时各通知一次，升级依赖后需重新核对事件顺序。

认证使用当前真实用户和 `cosmic-greeter` PAM 服务，检查认证结果、账号状态和最终用户名。只支持单次隐藏密码提示，暂不支持多轮验证和修改过期密码。程序不接受外部解锁信号。

壁纸取自 `/usr/local/lib/dam-greeter/wallpaper.jpg`，头像取自 AccountsService。只读取不超过 2 MiB、长宽均不超过 4096 像素的本地 JPEG 或 PNG 普通文件。缺少图片时使用纯色背景或用户名首字。
