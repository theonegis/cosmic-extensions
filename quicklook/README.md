# 独立文件预览和桌面测试

在此目录运行 `./prepare.sh` 下载并校验 Magnetar Peek 2.5.4，再运行 `./install-peek.sh` 安装到当前用户的应用目录，提供 org.gnome.NautilusPreviewer 服务。不会修改 Bennu、COSMIC Files、文件关联或快捷键。文件管理器是否调用 Peek 由应用自身决定。

`bash test-default.sh --desktop` 在临时 HOME、Xvfb 和嵌套的系统原版合成器中验证[独立桌面图标](../cosmic-overlays/)的双击、Enter 打开默认应用以及空格、F2 和 Esc 重命名操作。该脚本也供 [DAM 视觉测试](../cosmic-auto-build/) 使用。
