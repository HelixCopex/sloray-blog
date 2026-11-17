# ADR-0038：正文源码复制按钮替代 Mermaid 源码折叠区

- 状态：已接受（评论框动效与 Toast 退出曲线 Superseded by ADR-0039）
- 日期：2026-11-18
- 取代：ADR-0028 第 1 条的源码折叠区交互，其余隔离渲染决定保持有效

阅读端需要直接复制 Mermaid、代码块和独立公式源码，并避免在每幅图下占用额外空间。
统一在内容右上角放置 `code_xml` 图标，默认弱化，悬停与键盘聚焦时显示按钮背景。
触屏保持按钮可见。复制成功和失败均复用已有 Toast。

Mermaid 原始代码仍由服务端清洗并随 HTML 输出；有脚本时隐藏源码，图框内的按钮
直接复制它，绘图失败也可操作。禁用脚本时保留可阅读的源码，不再使用 details。
代码块复制未包含高亮标签的文本，独立公式从 KaTeX 的 TeX annotation 读取源码；行内公式不增加按钮。
公开正文、独立页面和动态写作预览共用组件，替换预览时自动绑定与清理事件。

Toast 与评论框进入使用 Material 3 emphasized-decelerate（350ms），退出使用
emphasized-accelerate（200ms），复用现有 motion tokens，并尊重 reduced-motion。成功/普通提示停留 2500ms，警告/错误停留 6000ms；悬停和键盘聚焦仍暂停自动关闭。
参考：[Applying easing and duration](https://m3.material.io/styles/motion/easing-and-duration/applying-easing-and-duration)。
