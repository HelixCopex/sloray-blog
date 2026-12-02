# ADR-0030：图表稳定占位与在线代码字体

- 状态：已接受。第 3 项 Superseded by [ADR-0071](0071-self-hosted-code-font.md)。
- 第 5 项收回曲线 Superseded by [ADR-0039](0039-dock-search-and-comment-transform.md)。
- 日期：2026-11-16

Mermaid 在靠近视口后才知道成图的尺寸，直接用成图替换源码会移动后续正文。公式与代码也需要分别使用
维护者指定的字体，在线字体的网络状态不应阻挡首屏阅读。

1. 保留 ADR-0028 的同源引擎和独立沙盒。SSR 为图表输出固定显示区域，浏览器只在区域内加入成图，
   宽图和高图在区域内滚动。区域使用主题的填充表面、24px 圆角和无外描边样式。渲染完成后复用图片的
   模糊与透明度过渡，减少动态效果时立即显示。主题切换使用相同区域。
2. 保留原生源码详情与无脚本阅读。只有用户展开源码时，源码占据额外的正文空间。图表无法渲染时显示源码。
3. 依维护者选择，代码和编辑器通过 Google Fonts CSS API 在线加载 JetBrains Mono，使用 400、500、700 字重。
   字体样式在页面加载后请求，`font-display: optional` 避免迟到的字体替换移动正在阅读的文字。
   无法访问字体服务时使用系统等宽字体。外部服务仅接收字体请求，文章和草稿文字不作为字体 API 参数。
4. 原生 MathML 优先使用本机 Times New Roman，缺失时用 Times 和衬线字体回退。
   普通变量采用该字体的斜体，避免 `math-auto` 将变量转换到另一套数学字母字形。显式的特殊数学字母保持原有语义。
5. 手机目录与 Dock 的展开和收起使用既有 Material 3 动效令牌。展开 350ms、收起 200ms，
   动效中保留文字原始大小。连续操作从当前可见尺寸继续，断点切换、减少动态效果和组件离开时清理动效。

验证包括加载前后几何、深浅色、源码回退、动画中间帧、键盘与减少动态效果，以及生产构建的移动端 Lighthouse。

[Material 3 动效](https://m3.material.io/styles/motion/easing-and-duration/tokens-specs)、
[Google Fonts CSS API](https://developers.google.com/fonts/docs/css2) 和
[Mermaid 主题配置](https://mermaid.js.org/config/theming.html)。
