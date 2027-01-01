# 用户级触控板手势

`drag` 只编译自研的 `drag.so`，使用系统的 libinput 和 cosmic-comp。依赖 C 编译器、pkg-config、libinput-dev 和发行版提供的三指拖动 API。安装入口 `switch/install-gestures` 还会验证窗口服务，需要 Wayland 开发包和已登录的 COSMIC 桌面。

用户启动器通过 LD_PRELOAD 在合成器进程中加载模块。它为指定触控板调用三指拖动开关，原版 libinput 决定何时开始拖动。快速起手可能需要更长判定时间。模块不修改触点数据，所有原始事件继续交给合成器。创建 `~/.config/disable-cosmic-native-drag` 可停用整个模块。

DAM 在包或模块变动时验证手势方向和动态链接。仅在验证通过后发布。找不到对应版本时使用原版。注销并重新登录后生效。

## 手势对照

在 `cosmic-settings workspaces` 将工作区方向设置为「水平」。这样工作区总览的缩略图排在顶部，四指左右滑动由 COSMIC 切换工作区。手势安装和自动更新都保留个人的工作区设置。

四指上滑打开工作区总览（Super+A），下滑通过 `dam-window.service` 的 `RTMIN+2` 信号调用 COSMIC 的最小化接口。没有焦点窗口时不操作其他窗口。沿用 COSMIC 首次移动的方向判定，纵向累计位移至少 60 个 libinput 单位且超过横向位移的 1.5 倍，松手时执行一次。取消、短滑、横滑均不会额外触发操作。

不再为五指捏合及张开编译触点和手势补丁。使用 Super+Space 打开应用网格、Super+D 显示桌面。升级前已启动的会话会继续运行旧手势库，重新登录后切换。

已有 DAM 手势服务及启动入口的本机，在仓库根目录运行 `cosmic-dam/backend/switch/install-gestures` 单独升级。脚本仅在安装期间临时保留待替换文件，成功后清理，只重启切换窗口服务。注销再登录后合成器才会载入新手势库。执行 `dam run drag` 重新核验，`dam logs drag` 查看日志，`~/.local/lib/desktop-appearance-manager/previous-window --check` 只读查看最小化支持、焦点和工作区窗口数量。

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
