# 用户级触控板手势

`drag` 只编译自研的 `drag.so`，使用系统的 libinput 和 cosmic-comp。依赖 C 编译器、pkg-config、libinput-dev 和发行版提供的三指拖动 API。安装入口 `switch/install-gestures` 还会验证窗口服务，需要 Wayland 开发包和已登录的 COSMIC 桌面。

用户启动器通过 LD_PRELOAD 在合成器进程中加载模块，只处理 `GXTP7863:00 27C6:01E0 Touchpad`。保留系统 libinput 的轻点、双指滚动和捏合。创建 `~/.config/disable-cosmic-native-drag` 再登录可停用整个模块。

系统 libinput 负责识别触点和手势。模块在目标触控板上关闭 libinput 自带的三指拖动，统一处理快慢三指滑动。识别为滑动后，未加速净位移达到 2 个归一化单位（约 0.05 毫米）便按下左键并发送当前帧的位移，此后逐帧跟随系统加速。起手不额外计时，不回放阈值内的抖动。系统区分轻点、滑动和捏合仍需要一定移动距离。

正常抬手后，若在 240 毫秒内再次识别到同一触控板的三指滑动，继续拖动。手势被取消、改用四指或按下实体鼠标键会立即松开，等待续拖时移动鼠标或滚动也会结束拖动。定时松键使用单次 timerfd 和合成器现有的事件循环，无需额外进程、轮询或原始输入权限。无法建立定时器时，抬手即松键。

DAM 在包或模块变动时验证三指事件序列、四指方向和合成器动态链接。若 libinput 改变滑动识别规则或合成器改变事件循环接口，需重新核对补偿逻辑。仅在验证通过后发布。找不到对应版本时使用原版。注销并重新登录后生效。

## 手势对照

在 `cosmic-settings workspaces` 将工作区方向设置为「水平」。这样工作区总览的缩略图排在顶部，四指左右滑动由 COSMIC 切换工作区。手势安装和自动更新都保留个人的工作区设置。

四指上滑打开工作区总览（Super+A），下滑通过 `dam-window.service` 的 `RTMIN+2` 信号调用 COSMIC 的最小化接口。没有焦点窗口时不操作其他窗口。沿用 COSMIC 首次移动的方向判定，纵向累计位移至少 60 个 libinput 单位且超过横向位移的 1.5 倍，松手时执行一次。取消、短滑、横滑均不会额外触发操作。

不再为五指捏合及张开编译触点和手势补丁。使用 Super+Space 打开应用网格、Super+D 显示桌面。升级前已启动的会话会继续运行旧手势库，重新登录后切换。

已有 DAM 手势服务及启动入口的本机，在仓库根目录运行 `cosmic-dam/backend/switch/install-gestures` 单独升级。安装时通过用户服务的桌面连接验证窗口操作，避免继承终端的应用磨砂代理。脚本仅在安装期间临时保留待替换文件，成功后清理。只有窗口服务程序变化时才重启该服务。注销再登录后合成器才会载入新手势库。执行 `dam run drag` 重新核验，`dam logs drag` 查看日志，`systemd-run --user --quiet --wait --pipe --collect ~/.local/lib/desktop-appearance-manager/previous-window --check` 只读查看最小化支持、焦点和工作区窗口数量。

## 离线回归

在本目录执行以下命令可用模拟输入验证快慢拖动、细微抖动、抬手续拖、定时松键、三指转四指、取消、无位移、设备移除及四指方向。测试只在临时目录中构建，使用 `cosmic-comp --help` 检查动态链接，不向桌面发送输入。

```sh
(
    set -eu
    tmp=$(mktemp -d)
    trap 'rm -rf -- "$tmp"' EXIT
    cp build key drag.c pointer.h swipe.h test.c testdrag.c "$tmp/"
    "$tmp/build" drag
)
```

## 查看状态

```sh
systemctl --user list-timers 'cosmic-local-build*'
journalctl --user -u cosmic-local-build@drag -n 60
~/.local/lib/cosmic-local-build/resolve drag
```

## 立即检查和重试

```sh
systemctl --user start cosmic-local-build@drag.service
```

## 关闭自动检查

```sh
systemctl --user disable --now cosmic-local-build@drag.{path,timer}
```

停用自动检查不会卸载已编译的模块。
