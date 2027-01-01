# WowType 输入法维护

`maintain` 保持候选窗、字体和输入法标签设置。顶栏的中、A、US 线框图标由 [Status Hub](../../../../../cosmic-status-hub/) 根据实时状态显示，颜色随面板前景色变化。原版 Fcitx 5 托盘模块无需替换。

[integration.conf](integration.conf) 只登记 WPS 候选窗维护任务。更新后完全退出输入法再启动或重新登录即可使用系统的托盘模块。WPS 缩放、输入法状态记忆和原有候选窗开关不变。
