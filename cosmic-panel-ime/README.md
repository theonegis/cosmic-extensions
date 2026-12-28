# COSMIC Panel IME

基于 Pop!_OS 26.04 的 [cosmic-panel](https://github.com/pop-os/cosmic-panel) 源码包，版本固定为 `1.12.0~1797539714~26.04~52b13c3`。上游许可证见 LICENSE.md。

面板内置的 Wayland 服务在宿主支持时公布 `zwp_text_input_manager_v3`。每次键盘焦点切换都按 seat 和客户端匹配输入对象，转发光标位置、预编辑、提交和删除事件。候选窗交由 Fcitx5 和当前输入法显示。小程序本身也需支持 text-input-v3。天气小程序所用的 libcosmic 版本需开启 single-instance 功能以接收输入法事件。

## 构建和安装

需要已启用源码仓库、Rust stable、patch 和 cosmic-panel 的构建依赖。先安装 [天气小程序](../cosmic-weather/)，并确认 ~/.local/bin 在会话 PATH 中排在 /usr/bin 之前。在本目录运行：

```sh
./build.sh
cargo build --locked --manifest-path ../cosmic-weather/Cargo.toml
./install.sh ../cosmic-weather/target/debug/cosmic-weather
```

构建脚本校验源码包 SHA-256，使用包内 vendor 依赖。重复构建会把旧构建目录保留在 build/panel.previous.*。安装脚本只安装到当前用户目录，不写入面板配置。原有天气程序和面板配置首次备份在 ~/.local/lib/cosmic-panel-ime 下。重新登录后启用。若系统面板版本变化，启动器会改用 /usr/bin/cosmic-panel，需针对新版本重新适配。

## 验证

在独立 Xvfb、D-Bus 会话和临时用户配置中运行嵌套 cosmic-comp、Fcitx5、补丁面板和天气小程序。点击天气 → 管理城市，聚焦搜索框，按 Ctrl + 空格切到 WowType，输入 shanghai。检查原生候选窗是否出现在输入框下方，空格选中“上海”，搜索结果应包含上海市。切换快捷键以个人配置为准。

本机测试使用 Fcitx5 5.1.19、WowType 0.7.18。测试会话的 Wayland 日志中，输入法调用 get_input_popup_surface，选词后发送 commit_string("上海")，小程序收到相同文字。未覆盖多显示器、分数缩放及其他输入法。

## 回退

临时停用可创建 ~/.config/disable-cosmic-panel-ime 文件，重新登录。删除该文件并重新登录可再次启用。

执行 `./install.sh --remove` 后重新登录可恢复系统面板。若天气二进制仍与补丁安装时相同，脚本同时恢复首次备份的天气程序。保留备份文件，不覆盖此后修改的顶栏配置。
