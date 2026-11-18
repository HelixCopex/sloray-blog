# ADR-0043：沉浸侧栏、媒体弹窗和覆盖式滚动条

- 状态：已接受
- 日期：2026-11-18
- Supersedes ADR-0040 在覆盖式滚动条区域使用原生滚动条拖动的约定。

桌面沉浸编辑保留原 Dock 和主题所配置的按钮。固定页眉整体置于编辑区上方，使用 Material 3 Standard 的 `default.spatial` 移到编辑器左侧锚点。移动端沿用底部 Dock。

媒体选择器保留原生模态框、焦点约束和 Esc。位移使用 `default.spatial`，内容透明度与聚焦、遮罩淡变使用 `default.effects`。关闭动效结束后再移除模态框并恢复到实际入口。

站点页面、编辑器与媒体选择器的纵向滚动条覆盖在滚动容器边缘，使正文可用宽度不随溢出和模态锁定变化。滑块与实际滚动位置联动，接受拖动、点击轨道和键盘操作。滚轮、触控惯性、锚点与历史仍使用浏览器的滚动容器。强制颜色模式、禁用 JavaScript 或不支持所需 API 的浏览器使用原生滚动条。

[Material 3 Motion](https://m3.material.io/styles/motion/overview/how-it-works) ·
[WAI-ARIA 滚动条](https://www.w3.org/TR/wai-aria-1.2/#scrollbar)
