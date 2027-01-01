# COSMIC Panel IME

基于 Pop!_OS 26.04 的 [cosmic-panel](https://github.com/pop-os/cosmic-panel) 源码包，版本固定为 `1.12.0~1797539714~26.04~52b13c3`。上游许可证见 LICENSE.md。

现在 [天气](../cosmic-weather/) 也支持在原版面板中打开独立管理窗口。该功能无需面板补丁。本模块仍供其他小程序的内嵌输入框和首帧修复使用。

面板内置的 Wayland 服务在宿主支持时公布 `zwp_text_input_manager_v3`。每次键盘焦点切换都按 seat 和客户端匹配输入对象，转发光标位置、预编辑、提交和删除事件。候选窗交由 Fcitx5 和当前输入法显示。小程序本身也需支持 text-input-v3。天气小程序所用的 libcosmic 版本需开启 single-instance 功能以接收输入法事件。

## 顶栏弹窗首帧

天气等小程序会先请求临时尺寸，再根据实际内容调整弹窗。旧面板在小程序提交内容前就绘制模糊背景，并可能把 1×1 的临时缓冲区拉伸到整个弹窗。现在面板照常应答 Wayland 的尺寸请求，等小程序提交首个绘图缓冲区后再按当前尺寸初始化 EGL。背景和文字在同一帧出现。已有弹窗后续仍按原逻辑刷新和调整大小。没有给天气小程序增加延时或修改天气缓存。

## 构建和安装

需要已启用源码仓库、Rust stable、patch 和 cosmic-panel 的构建依赖。先安装 [天气小程序](../cosmic-weather/)，并确认 ~/.local/bin 在会话 PATH 中排在 /usr/bin 之前。在本目录运行：

```sh
./build.sh
cargo build --release --locked --manifest-path ../cosmic-weather/Cargo.toml
./install.sh ../cosmic-weather/target/release/cosmic-weather
```

构建脚本校验源码包 SHA-256，使用包内 vendor 依赖。构建成功后替换原构建目录，失败时保留原目录。安装脚本只安装到当前用户目录，不写入面板配置。原有天气程序和面板配置首次备份在 ~/.local/lib/cosmic-panel-ime 下。重新登录后启用。独立安装绑定当前版本，更新系统面板后会回到系统版。

## Desktop Appearance Manager

在已安装 DAM、合成器和文件管理器定制的环境中，执行 `python3 -B ../cosmic-auto-build/install.py` 接入[自动构建](../cosmic-auto-build/)。面板任务使用已安装的源包版本，不受独立安装脚本中固定版本的限制。它分别检查输入转发和弹窗首帧补丁，跳过源码中已完整包含的改动，编译、校验后才替换本地程序。用 `dam tasks` 查看状态，`dam run panel` 手动触发，`dam logs panel` 查看结果。

重建不会主动关闭面板，完成后下次登录生效。若源码暂不可用、补丁冲突或编译失败，启动器使用系统版，定时任务稍后重试。上游若重写相关代码，仍需移植补丁并重新同步。

## 验证

在独立 Xvfb、D-Bus 会话和临时用户配置中运行嵌套 cosmic-comp、Fcitx5、补丁面板和天气小程序。点击天气 → 管理城市，聚焦搜索框，按 Ctrl + 空格切到 WowType，输入 shanghai。检查原生候选窗是否出现在输入框下方，空格选中“上海”，搜索结果应包含上海市。切换快捷键以个人配置为准。

本机测试使用 Fcitx5 5.1.19、WowType 0.7.18。测试会话的 Wayland 日志中，输入法调用 get_input_popup_surface，选词后发送 commit_string("上海")，小程序收到相同文字。未覆盖多显示器、分数缩放及其他输入法。

### 首帧回归检查

在隔离会话中使用本地样例预报，分别为面板和小程序启用 `WAYLAND_DEBUG=client` 并单独保存日志。连续打开和关闭天气三次，进入管理城市，再测试时钟日历。按各自的 `get_xdg_surface` 和 `get_popup` 跟踪弹窗对应的 `wl_surface`。面板首次附加弹窗缓冲区的时间应晚于小程序提交内容的时间。检查第一张可见画面中已有背景、文字和图标，且管理城市页能调整高度。只看最后一张截图无法检出空白首帧。

## 回退

临时停用可创建 ~/.config/disable-cosmic-panel-ime 文件，重新登录。删除该文件并重新登录可再次启用。

使用 DAM 时先运行 `dam disable panel` 暂停更新。确认 `~/.local/lib/cosmic-auto-build/previous/cosmic-panel` 与本目录 `launcher` 一致后，可用 `install -m755 launcher ~/.local/bin/cosmic-panel` 恢复独立启动器。

执行 `./install.sh --remove` 后重新登录可恢复系统面板。若天气二进制仍与补丁安装时相同，脚本同时恢复首次备份的天气程序。保留备份文件，不覆盖此后修改的顶栏配置。
