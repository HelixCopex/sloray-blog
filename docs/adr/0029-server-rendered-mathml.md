# ADR-0029：在服务端把正文公式转换为 MathML

- 状态：已接受
- 日期：2026-11-15

正文和写作预览需要显示分式、下标与求和上下限。读者可能关闭 JavaScript，也可能在窄屏上
通过键盘、放大文字或读屏软件阅读。每个公式都应进入公开页的首次 HTML 响应，预览和发布共用一套规则。

1. Postgres 的 `body_md` 保存 TeX 原文。`remark-math` 识别公式分隔符，Markdown 管线在正文
   清洗后提取行内公式、独立公式及 `math` 围栏中的纯文本。KaTeX 在服务端生成原生 MathML，
   包含保存 TeX 的 `annotation`。浏览器用系统数学字体排版，首屏无需下载公式引擎或字体。
2. 渲染关闭 KaTeX 的 `trust` 选项，限制宏展开与作者指定的尺寸。编辑中尚未写完的表达式，
   以及超出 KaTeX 支持范围的表达式，保留可读的代码。页面的 HTML 清洗规则继续用于作者输入。
3. 行内公式跟随文字，独立公式使用主题表面与轮廓色，超宽时在可聚焦的区域内滚动。
   升级公式引擎后，回归行内与独立排版、错误回退、目录锚点以及禁用 JavaScript 的阅读。
   发布目录附带解析器与渲染引擎的许可声明，位置为 `/licenses/markdown-math.txt`。

[GitHub 数学表达式语法](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/writing-mathematical-expressions)
与 [KaTeX 渲染选项](https://katex.org/docs/options)。
