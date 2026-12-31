# Unite App Icons

COSMIC 桌面上的 Colloid 图标尺寸扩展。依附于 Desktop Appearance Manager 的应用扫描任务，无需常驻进程。用户级安装，保留应用的原始图标与启动命令。

## 使用

需要用户目录里的 Colloid 主题、Python 3.11+、Pillow、librsvg、Cairo、gtk-update-icon-cache、用户级 systemd 和已有的 dam-scan 服务。标准版、亮色版和深色版共用 Colloid-Light/apps/scalable。

```sh
cd ~/Developer/cosmic-extensions/unite-app-icons
python3 -B -m unittest -v
python3 -B unite.py check
./install.sh
unite-app-icons status
```

安装后同时处理现有应用。DAM 检测到安装事件、登录后补扫或每 30 分钟定时扫描时，会在 dam-scan.service 结束前执行扩展。仅 COSMIC 会话自动执行，手动扫描请用 `unite-app-icons sync`。直接调用 `dam scan` 不会运行 systemd 的附加步骤。更新规则后重新运行安装脚本即可部署。

| 命令 | 效果 |
| --- | --- |
| `unite-app-icons check` | 预检，不写图标或启动项 |
| `unite-app-icons status` | 查看托管列表 |
| `unite-app-icons sync` | 立即检查新增、更新和已卸载的应用 |
| `unite-app-icons disable` | 暂停自动适配，恢复未被外部修改的启动项并移除本扩展创建的图标 |
| `unite-app-icons enable` | 恢复并扫描 |
| `journalctl --user -u dam-scan.service -n 30` | 查看最近自动扫描结果 |

在 DAM 的 profile.toml 中将要跳过的桌面 ID 加入 automation.exclude，或在 DAM 忽略该应用，再执行同步。多个应用共用同名图标时，只要仍有应用需要就会保留。

图标或托管启动项发生变化后，扩展会在主题缓存写入成功后刷新当前 Wayland 会话中名为 Dock 的 COSMIC 面板应用列表。每轮同步只刷新一次，应用列表可能短暂闪动。其他面板和运行中的应用保持不变。预检和无变化的扫描不会触发刷新。

## 绝对路径图标

当有效的启动项使用 `Icon=/opt/My App/share/logo.svg` 等绝对路径时，扩展直接读取原图。仅在需要缩放或居中时生成副本。文件名允许空格、中文以及桌面规范中的 `\s` 转义。不会把路径当作 shell 命令或展开变量。

- **系统启动项**保留在原处。扩展在 `~/.local/share/applications/` 写同名用户副本。每次从最新版系统文件读取数据，只替换主分组 `[Desktop Entry]` 的 `Icon=` 值。两个不同应用都使用 `logo.png` 时按桌面 ID 分别生成图标。
- **个人启动项**优先于系统文件。扩展先在 `~/.local/state/unite-app-icons/originals/` 备份原文，保留文件权限、注释和换行格式。符号链接、重复主图标字段和手动改过的托管文件均受保护。
- **DAM 已托管的启动项**由 DAM 自己写回并记录摘要，扩展只允许写入与原文件相比仅主图标字段不同的结果。为匹配 DAM 的 SVG 查找规则，位图以无损 PNG 嵌入 SVG。若 DAM 已选中原生主题图标则沿用它。
- **撤销与更新**由自动扫描或 `unite-app-icons sync` 处理。系统包卸载后清理扩展创建的副本。禁用时恢复个人原件或撤销覆盖。用户修改过的副本及其引用的图标会保留。输入文件内容、启动参数和个人备份不会发送到外部。

只处理可读取的本地静态图标。主分组的 `Exec=`、`TryExec=`、`Path=`、文件占位符和各个 `[Desktop Action …]` 分组原样保留。若启动器使用特定语言的 `Icon[语言]=` 或应用自行设置窗口图标，该处仍可能显示原图。

## 单独校准主题图标

默认保留 Colloid 原生图标。要校准某个应用使用的原生 SVG，可在 `~/.config/unite-app-icons/theme-apps.json` 中列出桌面 ID 和它原先的图标名，例如 `{"ai.storyteller.wordcraft":"io.gitlab.o20.word"}`。仅当两者都匹配时才测量，适合处理大于 56 或明显偏心的图标。

运行 `unite-app-icons sync` 后，扩展会为偏差超出容差的应用生成单独的等比例副本，仅更新该应用主分组的 Icon 值。原始 SVG、共享别名和其他引用它的应用保持原样。主题更新后会重新测量，若尺寸已合适或删除规则并同步，将恢复原启动项。DAM 自己托管的启动项、符号图标和手动改过的托管副本不会被这组选项覆盖。

## 尺寸与保护

- 按本机 Colloid 常用图标的实测比例，主体最长边为 64 中的 56。测量 Alpha ≥ 128 的可见边界，忽略浅色阴影的影响，保留长宽比，误差不超过 0.5 个逻辑像素的居中图标不处理。
- 对静态 SVG 用 librsvg 测量透明度，调整外层 SVG 的 viewBox，保留内部的路径、渐变、遮罩与矢量坐标。位图使用 Lanczos 重采样为 512 × 512 透明 PNG。保留原有形状、颜色，不绘制额外底板，不修改品牌图形。低清源文件放大不会增加细节。
- 从可见的 .desktop 项读取 Icon 名称，查找用户和系统的 hicolor、pixmaps、Flatpak 导出、Snap 等目录。优先使用 SVG 或高分辨率位图。保留 Colloid 已有图标和顶栏的 symbolic 图标，跳过隐藏项、动态或外链 SVG。应用自绘和无法从宿主机访问的沙箱资源不受主题覆盖。
- 仅在当前用户的 Colloid 应用图标目录补充缺失名称，记录在 ~/.local/state/unite-app-icons/manifest.json。通过源文件和输出文件摘要判断更新。手改过的输出不覆盖，缺失的托管文件会在下次扫描时重建。DAM 选择 Colloid-Tabler 时仍维护父主题 Colloid，保留 Unite 别名，不改写子主题。切换到其他图标系列时暂停生成。
- 如需完全卸载，先执行 `unite-app-icons disable`，再移除 ~/.config/systemd/user/dam-scan.service.d/60-unite-app-icons.conf、~/.local/bin/unite-app-icons 和 ~/.local/lib/unite-app-icons，最后执行 `systemctl --user daemon-reload`。保留源码不影响运行。
