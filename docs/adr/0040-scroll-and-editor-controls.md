# ADR-0040：平滑滚动、编辑区沉浸模式与手机 Dock 分组

- 状态：已接受
- 第 4 项的固定数量、必选按钮和桌面描边：Superseded by ADR-0041。
- 第 1 项的原生滚动条拖动在启用覆盖式滚动条的区域：Superseded by ADR-0043。
- 第 1 项的目录锚点平滑滚动：Superseded by ADR-0044。
- 日期：2026-11-18

1. 普通滚轮以 Material 3 short2 配合 standard-decelerate 响应，连续滚动累计目的地。
   平滑锚点、返回顶部和预览高亮框以 medium1 和 standard 曲线推进，光标驱动的自动对齐使用 short3。
   触控、滚动条拖动和精细滚动继续交给浏览器。锚点由 ClientRouter 和浏览器确定历史、焦点与落点，
   动画只衔接实际的滚动位置。回退和切页沿用路由器的滚动恢复。减少动态效果时直接到位。
2. 一个独立高亮层围住当前预览块，移动、尺寸和滚动分别更新，以免高亮框改变预览的可滚动范围。
3. 沉浸模式保持同一个原生编辑表单，便于保留未保存的正文、撤销历史和 Dock 操作。
   备注随该内容的版本检查保存，公共查询不读取备注。只修改文章备注不写入正文修订。
4. 手机 Dock 分组按页面类型配置。窄屏保留两个必要编辑操作和有限数量的自定义入口，
   桌面将对应的收起组标以边框。分组与主题 JSON 分列存储，使回滚后的旧程序仍能读取原来的 JSON。
   启用快照中记录分组对应版本，旧程序切换主题后重新升级可按版本识别过时分组。

时长与缓动沿用 [Material Components Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md#curves-easing--duration)。
