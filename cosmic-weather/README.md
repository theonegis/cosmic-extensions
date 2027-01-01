# COSMIC Weather

原生 COSMIC 顶栏小程序。点击天气图标查看当前天气、未来 5 个小时和最多 5 天的预报。界面使用 Rust 与 libcosmic，内嵌的天气查询程序由系统 Python 3 在后台运行。

## 本机安装

在项目目录运行以下命令编译并安装 Release 版本，不需要管理员权限。

```sh
make install
```

需要 Rust stable、Cargo、libcosmic 编译依赖、Python 3.9 以上及系统时区数据库。默认安装到 ~/.local/bin 与 ~/.local/share/applications，登录环境 PATH 需要包含 ~/.local/bin。

在 COSMIC 设置中进入「桌面 → 面板 → 配置面板小程序」，添加「天气」或「COSMIC Weather」。如果面板只在登录时刷新列表，重新登录再添加。它不会作为独立应用显示在应用库。

1. 点击顶栏天气图标，输入城市中文名、拼音或英文名，按回车或点击「搜索」。
2. 根据地区选择候选项，所选城市加入收藏并显示在顶栏。
3. 在「切换城市」中添加、切换、移除城市，或开启顶栏城市名。
4. 弹窗底部按所选城市的时区显示当天日期，例如「12月30日 星期三」。日期独立于天气缓存，跨天时会自动更新。逐小时预报保留当地时刻，温度单位为摄氏度。
5. 右上角可手动刷新。天气图标旁的感叹号表示刷新失败，页面会保留上次成功的结果。

## 中文输入

小程序启动时检查面板能否转发 Wayland 文字输入协议。在支持 text-input-v3 的面板中，继续直接在弹窗内管理城市。原版面板未提供该协议时，天气通过桌面入口的 `X-HostWaylandDisplay=true`，仅在添加或切换城市时打开独立管理窗口。关闭后顶栏自动重新读取城市列表，仍使用原来的 cities.json。更新后需要让面板重新加载小程序和 desktop 入口。

两种路径均使用系统输入法。按 Ctrl + 空格切换 WowType（以个人快捷键为准），用空格或数字选词。窗口启动失败时，下次点击可在原弹窗输入拼音或粘贴中文。新路径只服务于天气，不替其他小程序补充输入协议或修复旧版面板的弹窗首帧。已有 [cosmic-panel-ime](../cosmic-panel-ime/) 的用户无需更改设置。

`bash tests/host-ime.sh` 在独立 Xvfb、D-Bus、COSMIC 和 Fcitx 会话中运行原版面板，使用空城市列表，验证拼音 shanghai 的原生候选窗和“上海”上屏。需要 Release 构建、WowType、Pillow 和 XTest，日志和截图仅写入忽略的 build/host-ime。

## 数据和网络

- 地名与坐标来自 [Open-Meteo Geocoding / GeoNames](https://open-meteo.com/en/docs/geocoding-api)。点击搜索后才提交查询词。
- 中国大陆城市优先使用 [UApi](https://uapis.cn/docs/api-reference/get-misc-weather)，发送城市名。接口未返回匹配的城市与省份、限流或出错时，使用坐标查询 [Open-Meteo](https://open-meteo.com/en/docs)。其他地区默认使用 Open-Meteo。不会请求设备定位。
- 每 15 分钟检查一次，当前城市缓存满 90 分钟后才自动刷新。失败后会在下次检查时重试。仅自动刷新当前城市。匿名额度可能与同一公网 IP 的其他调用者共享，手动刷新和切换到无缓存的城市也会产生请求。
- 选用 GNOME [libgweather](https://gnome.pages.gitlab.gnome.org/libgweather/method.Info.set_contact_info.html) 时，需要安装 gir1.2-gweather-4.0 和 python3-gi，并在启动面板前通过会话环境变量 COSMIC_WEATHER_CONTACT 提供真实、可公开的开发者邮件或联系表单地址。该值会随请求发给服务方。此模式优先使用 [MET Norway](https://www.met.no/)，失败后回到默认来源。默认模式不需要 GNOME 依赖或密钥。
- 收藏及最近天气写入 ~/.config/cosmic-weather/cities.json，遵循 XDG_CONFIG_HOME。卸载时先从面板移除小程序，再运行 `make uninstall`。保留城市配置。

## 验证

运行 `make test` 进行离线测试并校验桌面入口，需 desktop-file-utils。使用 `cargo clippy --locked --all-targets` 检查 Rust 代码。项目许可证为 GPL-3.0-only。
