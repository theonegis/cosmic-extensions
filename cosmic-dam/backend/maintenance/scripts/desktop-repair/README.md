# 微信字体与输入法维护

用户级任务 `wechat` 监听软件包状态与关联文件。升级后验证 Noto Emoji 的数字和表情字形，必要时生成微信专用字体。需要 C 编译器、HarfBuzz 开发文件和 Python 字体工具。验证失败时保留上一份有效配置，重新打开微信后生效。

手动检查

```sh
systemctl --user start desktop-repair@wechat.service
systemctl --user list-timers 'desktop-repair*'
journalctl --user -u 'desktop-repair@*.service' -n 50 --no-pager
```

暂停自动维护，不卸载已有修复

```sh
systemctl --user disable --now desktop-repair@wechat.{path,timer}
```

原始启动项与微信配置在 backup 目录。releases 按组件和版本存放已验证的文件。微信专用配置和启动命令以维护目录里的模板为准，修改时请同步模板。

## 微信行内拼音

在 COSMIC 下，微信 4.1.13.29 使用 Wayland 的 text-input-v3 时，输入未确认的拼音后切换焦点，可能出现候选窗消失、带下划线的拼音留在原输入框且退格无效的情况。用户级 [微信启动项](wechat.desktop) 保留 Wayland 窗口，改由 Qt 的 Fcitx 模块直接处理预编辑和失焦清理。更新后从托盘退出微信，再从应用列表启动。

微信的 Qt 候选窗可能不显示 SVG 高亮和翻页图标。[WowType 维护程序](../cosmic-wowtype-settings/maintain) 优先使用已安装的同主题 PNG，缺少时沿用对应的 SVG。浅色和深色主题均保留圆角背景与高亮底色。

可在未登录微信的网络设置中用空白输入框复测，不用保存设置。切换到 WowType，输入 `wo`，按两次退格应依次显示 `w` 和空白。再次输入 `wo`，切到另一栏后返回，检查是否残留带下划线的拼音。最后输入 `wo` 并按空格，确认可以用退格删除“我”。
