# ADR-0071　站内自托管代码字体

- 状态：已接受。取代 [ADR-0030](0030-diagram-frames-and-online-code-font.md) 第 3 项。
- 日期：2026-12-03

## 背景

ADR-0030 依维护者当时的选择，在页面加载后通过 Google Fonts CSS API 请求 JetBrains Mono。
这种方式会把访客的字体请求发往第三方，且 `fonts.googleapis.com` 与 `fonts.gstatic.com`
在中国大陆经常不可达或响应不稳定。字体请求失败时页面只能退回系统等宽字体，
代码、章节编号和时间线日期的排版会与设计稿不一致；无脚本访问也会触发同样的外部请求。
Plus Jakarta Sans 已经以站内 `@font-face` 和随构建产出的 woff2 子集提供，代码字体没有理由继续依赖外部服务。

## 决策

- 将 JetBrains Mono 的 Latin 可变子集（字重 100–800，约 40 KB）作为构建资源放在
  `web/src/assets/jetbrains-mono-latin.woff2`，通过 `web/src/styles/mono-font.css` 声明
  `@font-face`，并在 `BaseLayout.astro` 中与 Plus Jakarta Sans 一样直接引入。
- 删除 Google Fonts 的 `preconnect`、`noscript` 样式表和运行时加载脚本。
  浏览器只在页面实际使用等宽字体时请求同源字体资源，不再向任何字体第三方发送请求。
- 继续使用 `font-display: swap`，并用 `unicode-range` 限定 Latin 子集；
  中文和子集外的字符仍回退到 `Sloray Han` 与系统等宽字体。
- 字体文件按 SIL Open Font License 1.1 分发，许可证随项目保存在
  `web/public/licenses/jetbrains-mono.txt`。

## 后果

- 生产构建增加一个约 40 KB 的不可变缓存资源；页面不再依赖 Google Fonts 的可用性，
  中国大陆、内网和无外网环境（包括禁用 JavaScript 的阅读页）都能显示同一套代码字体。
- 字体更新需要重新下载子集并替换随仓库分发的 woff2，升级时同时核对上游版本与 OFL 文本。
- 回滚到旧二进制会恢复外部字体请求；数据库和内容不受影响。

[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono)、
[SIL Open Font License](https://openfontlicense.org) 和
[Plus Jakarta Sans 的站内实现](../../web/src/styles/latin-font.css)。
