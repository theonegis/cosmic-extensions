# COSMIC Window State

[cosmic-switcher](../cosmic-switcher/) 复用常驻进程的 Wayland 窗口事件。最后一个同 ID 的普通窗口关闭时记下最大化状态，下次打开第一个普通窗口时按需请求最大化。服务启动时已存在的窗口不会被重排。忽略最小化、全屏和疑似弹窗的窗口。应用没有正确提供 ID 或几何信息时可能无法恢复。

按应用在 `~/.local/state/cosmic-window-state/` 保存 `.maximized`，只在状态改变时写入。不保存文档名。兼容旧 `.state` 的最大化字段。协议不支持任意移动及缩放其他应用，具体位置、普通尺寸由应用和系统决定。

## 原版合成器

安装新版 Switcher 即启用最大化记忆。迁移到[独立磨砂](../blur-app-shell/)后，窗口位置和分屏尺寸恢复 COSMIC 原生处理。保留两组方向键绑定，Super+Shift+方向键不再按 8 像素微移。`nudge.patch` 和 `snap-size.patch` 是旧版实现，DAM 不再构建或加载它们。
