# COSMIC Panel Frost

继续由系统的 `/usr/bin/cosmic-panel` 提供顶栏和 Dock。独立 Rust 进程只调整弹窗的 Wayland 背景磨砂请求，不修改面板源码、主题或小程序布局。天气使用[独立城市管理窗口](../cosmic-weather/#中文输入)，由宿主桌面提供中文输入和原生候选窗。其他小程序的内嵌输入框不会自动获得输入法协议。

## 安装与停用

需要 Linux、Rust stable、已安装的 COSMIC 面板和完整仓库。会话的 PATH 中 `~/.local/bin` 需排在 `/usr/bin` 前。进入本目录执行以下命令。

```sh
cargo build --release --locked
cargo test --release --locked
python3 -B -m unittest discover -s tests
python3 -B install.py
```

安装器识别旧版面板启动器，保留手动修改的文件和停用设置。由旧补丁升级时先更新 DAM，并用 `systemctl --user disable --now cosmic-local-build@panel.timer cosmic-local-build@panel.path` 停止原维护任务。保存工作并重新登录。可用 `readlink /proc/$(pgrep -x cosmic-panel)/exe` 检查系统面板，确认它有一个 `cosmic-panel-frost --relay` 子进程。避免手动并行启动另一个面板，COSMIC 会话负责配对面板与通知连接。

DAM 的「常驻功能 → 面板弹窗磨砂」控制下次登录是否启用。也可创建 `~/.config/disable-cosmic-panel-frost` 暂停，移除后恢复。系统包变化时 `clients` 检查动态链接、离线自检和受管入口，缺库时尝试从干净的仓库重新编译扩展。手动运行 `dam run clients`，使用 `dam logs clients` 查看结果。

## 原理和范围

原版面板可能先将 1×1 占位缓冲区拉伸至弹窗尺寸，磨砂提前出现。启动器建立一对私有套接字，原进程执行系统面板，保留会话进程关系和通知描述符。子进程复用[独立磨砂的传输代码](../blur-app-shell/native/src/wire.rs)，不读取像素或记录输入。它为新建的 xdg_popup 暂存磨砂区域，在首个有效缓冲区挂载时提交。取消弹窗就释放区域。顶栏本体、输入事件、提交和帧回调照常转发。

支持 wl_shm 和 linux-dmabuf。宽高均不超过 4 个像素的缓冲区按占位处理，未知格式直接放行。上游改变占位方式或协议后应复测。若辅助程序自检失败或已有 WAYLAND_SOCKET，则直接运行系统面板。转发异常可能导致面板和通知服务重启。运行目录内的 `cosmic-panel-frost.failed` 会让后续启动跳过扩展，排查后可移除。

## 隔离回归

需要 Xvfb、D-Bus、XTest、xwininfo、Pillow、支持 Wayland 调试日志的系统合成器及已构建的天气和 Shell Kit。可用 TEST_WEATHER、TEST_KIT 指定程序绝对路径。受测显示、HOME 和会话总线均为临时环境。

```sh
for widget in weather time battery; do bash tests/nested.sh "$widget" || exit 1; done
TEST_PANEL="$PWD/target/release/cosmic-panel-frost" bash ../cosmic-weather/tests/host-ime.sh
TEST_PANEL="$PWD/target/release/cosmic-panel-frost" ONLY_BANNERS=1 BANNER_PANEL=1 OVERVIEW_LIGHT=1 bash ../cosmic-shell-kit/tests/nested.sh
```

每个弹窗打开四次，检查首帧对比度、点击外部关闭及合成器端的请求顺序。独立测试覆盖 WowType 候选和上屏、通知历史和操作回调。软件渲染测试不能覆盖所有 GPU、多屏或缩放组合。
